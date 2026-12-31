<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { get } from "svelte/store";
  import { authorizeActivity, describeActivityError, joinActivity, loadCatalog, OP_ACTIVITY_ACTION } from "../lib/activities";
  import type { ActivitySession } from "../lib/activityState";
  import { ApiError, absoluteUrl } from "../lib/api";
  import {
    BridgeHost,
    BridgeRefusal,
    FRAME_ALLOW,
    FRAME_REFERRER_POLICY,
    FRAME_SANDBOX,
    approvedEntry,
    buildContext,
    createBridgeToken,
    frameUrl,
    publicAddress,
  } from "../lib/embeddedBridge";
  import type { ApprovedEntry, BridgeLayout, ContextChannel, ContextUser } from "../lib/embeddedBridge";
  import { onDispatch } from "../lib/panels";
  import { DESKTOP } from "../lib/platform";
  import { STEADY_REASON, whenSteady } from "../lib/steady";
  import { app, dmTitle, findUser } from "../lib/store";
  import { sendGatewayOp } from "../lib/sharedActions";
  import Icon from "./Icon.svelte";

  type Props = {
    session: ActivitySession;
    layout: BridgeLayout;
    onleave: () => void;
    onverified?: (origin: string | null) => void;
  };

  type View =
    | { status: "loading" }
    | { status: "desktop" }
    | { status: "unapproved" }
    | { status: "unavailable" }
    | { status: "stale" }
    | { status: "mounted"; entry: ApprovedEntry; src: string; host: BridgeHost; key: number };

  type Consent = { settle: (granted: boolean) => void };

  const HANDSHAKE_MS = 15_000;

  let { session, layout, onleave, onverified }: Props = $props();

  let view = $state<View>({ status: "loading" });
  let frame = $state<HTMLIFrameElement | null>(null);
  let greeted = $state(false);
  let stalled = $state(false);
  let consent = $state<Consent | null>(null);
  let steady = $state(false);
  let granted = false;
  let loads = 0;
  let mounts = 0;
  let handshake: ReturnType<typeof setTimeout> | null = null;
  let stopDispatch: (() => void) | null = null;
  let deciding: Promise<boolean> | null = null;

  const sessionId = untrack(() => session.session_id);
  const activityId = untrack(() => session.activity_id);
  let name = $state(untrack(() => session.name));
  let changed = $state(false);

  function person(id: string): ContextUser | null {
    const user = findUser(get(app), id);
    return user === null
      ? null
      : {
          id: user.id,
          username: user.username,
          display_name: user.display_name ?? null,
          avatar_url: publicAddress(absoluteUrl(user.avatar_url), window.location.origin),
        };
  }

  function place(): ContextChannel {
    const state = get(app);
    const channel = state.channels.find((entry) => entry.id === session.channel_id);
    if (channel !== undefined) {
      const guild = state.guilds.find((entry) => entry.id === channel.guild_id);
      return {
        id: channel.id,
        name: channel.name,
        kind: channel.kind === "voice" || channel.kind === "stage" ? "voice" : "text",
        guild_id: channel.guild_id,
        guild_name: guild?.name ?? null,
      };
    }
    const dm = state.dms.find((entry) => entry.id === session.channel_id);
    return {
      id: session.channel_id,
      name: dm === undefined ? "" : dmTitle(state, dm),
      kind: dm?.is_group === true ? "group" : session.guild_id ? "text" : "dm",
      guild_id: session.guild_id ?? null,
      guild_name: null,
    };
  }

  function context(): Record<string, unknown> | null {
    const state = get(app);
    if (state.user === null) {
      return null;
    }
    return buildContext({
      session,
      selfId: state.user.id,
      user: person,
      channel: place(),
      locale: "fr",
      theme: state.settings.ui.theme,
      layout,
    });
  }

  function decide(): Promise<boolean> {
    if (granted) {
      return Promise.resolve(true);
    }
    deciding ??= new Promise<boolean>((resolve) => {
      consent = {
        settle: (answer) => {
          consent = null;
          deciding = null;
          granted = answer;
          resolve(answer);
        },
      };
    });
    return deciding;
  }

  async function authorize(): Promise<{ code: string; expires_in: number }> {
    if (view.status !== "mounted") {
      throw new BridgeRefusal("unavailable", "no code could be issued");
    }
    const { entry, key } = view;
    if (!(await decide())) {
      throw new BridgeRefusal("refused", "the user declined");
    }
    try {
      const issued = await authorizeActivity(sessionId, { name, entry_url: entry.url });
      return { code: issued.code, expires_in: issued.expires_in };
    } catch (failure) {
      if (!(failure instanceof ApiError) || failure.code !== 40183) {
        throw new BridgeRefusal("unavailable", "no code could be issued");
      }
    }
    granted = false;
    changed = true;
    if (!(await readAgain(entry)) || view.status !== "mounted" || view.key !== key) {
      throw new BridgeRefusal("unavailable", "the application changed");
    }
    return authorize();
  }

  async function readAgain(shown: ApprovedEntry): Promise<boolean> {
    try {
      const catalog = await loadCatalog();
      const entry = approvedEntry(catalog, activityId);
      name = titleOf(catalog);
      if (entry !== null && entry.url === shown.url) {
        return true;
      }
      onverified?.(null);
      view = { status: "unapproved" };
    } catch {
      return false;
    }
    return false;
  }

  function titleOf(catalog: Awaited<ReturnType<typeof loadCatalog>>): string {
    return catalog.find((entry) => entry.activity_id === activityId)?.name ?? name;
  }

  async function setReady(ready: boolean): Promise<void> {
    const self = get(app).user?.id ?? null;
    const seat = session.participants.find((entry) => entry.user_id === self);
    if (seat === undefined) {
      throw new BridgeRefusal("unavailable", "the session is over");
    }
    try {
      await joinActivity(sessionId, seat.role, ready);
    } catch (failure) {
      throw new BridgeRefusal("refused", describeActivityError(failure, "the host refused"));
    }
  }

  function post(message: Record<string, unknown>): void {
    frame?.contentWindow?.postMessage(message, "*");
  }

  function mount(entry: ApprovedEntry): void {
    const token = createBridgeToken();
    const src = frameUrl(entry, token);
    if (src === null) {
      view = { status: "unapproved" };
      return;
    }
    const host = new BridgeHost(token, post, {
      context,
      action: (payload) => sendGatewayOp(OP_ACTIVITY_ACTION, { session_id: sessionId, payload }),
      setReady,
      leave: onleave,
      authorize,
    });
    loads = 0;
    mounts += 1;
    greeted = false;
    stalled = false;
    view = { status: "mounted", entry, src, host, key: mounts };
    onverified?.(entry.origin);
    if (handshake !== null) {
      clearTimeout(handshake);
    }
    handshake = setTimeout(() => {
      stalled = !greeted;
    }, HANDSHAKE_MS);
  }

  async function open(): Promise<void> {
    if (DESKTOP) {
      view = { status: "desktop" };
      return;
    }
    view = { status: "loading" };
    try {
      const catalog = await loadCatalog();
      const entry = approvedEntry(catalog, activityId);
      name = titleOf(catalog);
      if (entry === null) {
        view = { status: "unapproved" };
      } else {
        mount(entry);
      }
    } catch {
      view = { status: "unavailable" };
    }
  }

  function onMessage(event: MessageEvent): void {
    if (view.status !== "mounted") {
      return;
    }
    const host = view.host;
    host.receive({ source: event.source, data: event.data }, frame?.contentWindow ?? null, performance.now());
    if (host.ready && !greeted) {
      greeted = true;
      stalled = false;
    }
  }

  function onLoad(): void {
    if (view.status !== "mounted") {
      return;
    }
    if (loads > 0) {
      view.host.reset();
      greeted = false;
    }
    loads += 1;
  }

  function onViolation(event: SecurityPolicyViolationEvent): void {
    if (view.status !== "mounted" || event.effectiveDirective !== "frame-src") {
      return;
    }
    if (event.blockedURI === view.entry.origin || event.blockedURI.startsWith(`${view.entry.origin}/`)) {
      view = { status: "stale" };
      onverified?.(null);
    }
  }

  function onEvent(event: string, payload: Record<string, unknown>): void {
    if (view.status !== "mounted" || payload.session_id !== sessionId) {
      return;
    }
    if (event === "ACTIVITY_ACTION") {
      view.host.emit("action", { user_id: payload.user_id, seq: payload.seq, payload: payload.payload ?? null });
    } else if (event === "ACTIVITY_STATE_PATCH") {
      view.host.emit("state", {
        user_id: payload.user_id,
        seq: payload.seq,
        set: payload.set ?? {},
        unset: payload.unset ?? [],
      });
    } else if (event === "ACTIVITY_REJECTED") {
      view.host.emit("rejected", { reason: payload.reason });
    }
  }

  $effect(() => {
    const current = session.seq >= 0 && layout !== null ? context() : null;
    if (view.status === "mounted" && greeted && current !== null) {
      untrack(() => view.status === "mounted" && view.host.emit("context", current));
    }
  });

  onMount(() => {
    stopDispatch = onDispatch(onEvent);
    window.addEventListener("message", onMessage);
    document.addEventListener("securitypolicyviolation", onViolation);
    void open();
  });

  $effect(() => (consent === null ? undefined : whenSteady((ready) => (steady = ready))));

  onDestroy(() => {
    if (view.status === "mounted") {
      view.host.emit("closed", { reason: "left" });
    }
    consent?.settle(false);
    stopDispatch?.();
    window.removeEventListener("message", onMessage);
    document.removeEventListener("securitypolicyviolation", onViolation);
    if (handshake !== null) {
      clearTimeout(handshake);
    }
  });
</script>

<div class="embedded" data-testid="embedded-activity" data-status={view.status} data-greeted={greeted}>
  {#if view.status === "mounted"}
    {#if consent !== null}
      <div
        class="consent"
        role="group"
        aria-label="Demande d'identification"
        data-testid="activity-consent"
        data-rcord-protected="activity-consent"
      >
        <Icon name="shield" size={18} />
        <p>
          {#if changed}
            <strong data-testid="activity-consent-changed">Cette application vient de changer : relisez avant de répondre.</strong><br />
          {/if}
          <strong>{name}</strong> demande à confirmer votre identité : votre identifiant, votre nom et votre avatar seront transmis
          à son serveur. Aucun accès à votre compte, à vos messages ni à vos autres serveurs.
        </p>
        <button type="button" class="button-quiet ui-compact" data-testid="activity-consent-deny" onclick={() => consent?.settle(false)}>
          Refuser
        </button>
        <button type="button" class="button-primary ui-compact" data-testid="activity-consent-allow" aria-describedby="activity-consent-wait" disabled={!steady} onclick={() => consent?.settle(true)}>
          Autoriser
        </button>
        <span class="sr-only" id="activity-consent-wait">{steady ? "" : STEADY_REASON}</span>
      </div>
    {/if}
    {#if stalled}
      <p class="ui-alert warning stalled" role="status" data-testid="embedded-stalled">
        <Icon name="hourglass" size={16} />
        <span>L'application n'a pas encore répondu. Si la page reste vide, rechargez-la.</span>
        <button type="button" class="button-quiet ui-compact" onclick={() => view.status === "mounted" && mount(view.entry)}>
          Recharger l'application
        </button>
      </p>
    {/if}
    {#key view.key}
      <iframe
        bind:this={frame}
        class="frame"
        title={`Application ${name}`}
        src={view.src}
        sandbox={FRAME_SANDBOX}
        allow={FRAME_ALLOW}
        referrerpolicy={FRAME_REFERRER_POLICY}
        loading="eager"
        data-testid="embedded-frame"
        onload={onLoad}
      ></iframe>
    {/key}
  {:else if view.status === "loading"}
    <p class="state" role="status" data-testid="embedded-loading">Vérification de l'application…</p>
  {:else}
    <div class="state" role="alert" data-testid="embedded-refused">
      <span class="mark" aria-hidden="true"><Icon name={view.status === "desktop" ? "external" : "shield"} size={22} /></span>
      {#if view.status === "desktop"}
        <h3>Disponible dans le client web</h3>
        <p>
          Les applications tierces ne s'ouvrent pas dans rcord.exe : sa politique de sécurité est figée à la compilation. Ouvrez votre
          instance dans un navigateur pour y participer. Les activités natives restent disponibles ici.
        </p>
      {:else if view.status === "stale"}
        <h3>Rechargez rcord pour ouvrir cette application</h3>
        <p>Elle a été approuvée après l'ouverture de cette page : la liste des applications autorisées se met à jour au rechargement.</p>
        <button type="button" class="button-primary" data-testid="embedded-reload" onclick={() => window.location.reload()}>
          Recharger rcord
        </button>
      {:else if view.status === "unapproved"}
        <h3>Application non approuvée</h3>
        <p>Cette application n'est pas, ou n'est plus, approuvée par l'administrateur de l'instance. Elle ne peut pas être ouverte.</p>
      {:else}
        <h3>Application indisponible</h3>
        <p>La liste des applications approuvées n'a pas pu être vérifiée. Vérifiez la connexion au serveur, puis réessayez.</p>
        <button type="button" class="button-quiet" data-testid="embedded-retry" onclick={() => void open()}>Réessayer</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .embedded {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background-color: var(--rcord-surface-inset);
  }
  .frame {
    flex: 1;
    width: 100%;
    min-height: 0;
    border: 0;
    background-color: var(--rcord-surface-inset);
  }
  .consent {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 10px;
    padding: 10px 14px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-bg-accent-faint);
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .consent p {
    flex: 1 1 280px;
    margin: 0;
    line-height: 1.45;
  }
  .stalled {
    flex: none;
    align-items: center;
    margin: 8px;
  }
  .stalled span {
    flex: 1;
  }
  .state {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    margin: 0;
    padding: 24px;
    color: var(--rcord-text-muted);
    text-align: center;
  }
  .state h3 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
  }
  .state p {
    max-width: 46ch;
    margin: 0;
    font-size: var(--rcord-font-size-sm);
    line-height: 1.5;
  }
  .mark {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-accent);
  }
</style>
