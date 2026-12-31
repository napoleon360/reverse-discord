<script lang="ts">
  import { untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { InstallPreview } from "../lib/appTypes";
  import { motion } from "../lib/avatarMotion";
  import { installPreview } from "../lib/botsApi";
  import { avatarPicture, initials } from "../lib/format";
  import { FAULTS, forbiddenTo, readRequest, requestedFlags, signsIn } from "../lib/oauth";
  import type { AuthorizationPreview, OauthScope } from "../lib/oauth";
  import { answerSignIn, previewSignIn, refusalKind, refusalText } from "../lib/oauthApi";
  import { NEVER_RECEIVED, RECEIVED } from "../lib/personalApps";
  import { accountSwitcher } from "../lib/profileModal";
  import { STEADY_REASON, whenSteady } from "../lib/steady";
  import { app, selectGuild } from "../lib/store";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";

  type Props = { onclose: () => void };

  let { onclose }: Props = $props();

  const asking = readRequest(window.location.search);
  const flags = requestedFlags(asking?.permissions ?? 0);

  let preview = $state<AuthorizationPreview | null>(null);
  let robot = $state<InstallPreview | null>(null);
  let refused = $state<string | null>(asking === null ? "Ce lien de connexion est incomplet ou mal écrit." : null);
  let failure = $state<string | null>(null);
  let changed = $state<"account" | "request" | null>(null);
  let steady = $state(false);
  let retryable = $state(false);
  let shareEmail = $state(false);
  let shareGuilds = $state(false);
  let picked = $state("");
  let permissions = $state(asking?.permissions ?? 0);
  let busy = $state(false);
  let leaving = $state(false);
  let joined = $state<{ id: string; name: string } | null>(null);
  let carried = $state(false);
  let turn = 0;
  let reader: string | null = null;

  const user = $derived($app.user);
  const holder = $derived($app.user?.id ?? null);
  const icon = $derived(avatarPicture(preview?.icon_url ?? null, { motion: $motion, always: true }));
  const face = $derived(avatarPicture(user?.avatar_url ?? null, { motion: $motion, always: true }));
  const asksRobot = $derived(has("bot"));
  const asksGuilds = $derived(has("guilds") || has("guilds.members.read"));
  const asksAccount = $derived(signsIn(preview?.scopes ?? []));
  const place = $derived(
    preview?.returns_to === undefined
      ? null
      : preview.returns_to.local
        ? "une application sur cet appareil"
        : preview.returns_to.host,
  );
  const offered = $derived(
    (robot?.guilds ?? []).filter((guild) => asking?.onlyThatGuild !== true || guild.id === asking.guildId),
  );
  const choices = $derived(
    offered.map((guild) => ({
      value: guild.id,
      label: guild.name,
      disabled: guild.installed === true && !asksAccount,
      hint: guild.installed === true ? "déjà présent" : undefined,
    })),
  );
  const free = $derived(choices.filter((choice) => !choice.disabled));
  const chosen = $derived(
    picked !== "" ? picked : (free.find((choice) => choice.value === asking?.guildId) ?? free[0])?.value ?? "",
  );
  const alreadyThere = $derived(offered.some((guild) => guild.id === chosen && guild.installed === true));
  const guildsHint = $derived(
    has("guilds.members.read")
      ? "Leur nom, leur image, vos permissions, votre pseudo et vos rôles. Aucun salon."
      : "Leur nom, leur image et vos permissions. Aucun salon.",
  );

  $effect(() => {
    if (holder !== null && asking !== null) {
      untrack(() => void load());
    }
  });

  $effect(() => {
    steady = false;
    return preview === null || $accountSwitcher ? undefined : whenSteady((ready) => (steady = ready));
  });

  function has(scope: OauthScope): boolean {
    return preview?.scopes.includes(scope) === true;
  }

  async function load(): Promise<void> {
    if (asking === null) {
      return;
    }
    const mine = ++turn;
    preview = null;
    robot = null;
    failure = null;
    refused = null;
    retryable = false;
    try {
      const read = await previewSignIn(asking.query);
      const bot = read.fault === undefined && read.scopes.includes("bot") ? await installPreview(read.application_id) : null;
      if (mine !== turn) {
        return;
      }
      const same = reader === read.account_id;
      reader = read.account_id;
      shareEmail = read.email !== undefined && !read.sheltered && (!same || shareEmail);
      shareGuilds = !read.sheltered && (!same || shareGuilds);
      picked = same && bot?.guilds.some((guild) => guild.id === picked) === true ? picked : "";
      robot = bot;
      preview = read;
    } catch (error) {
      if (mine === turn) {
        explain(error);
      }
    }
  }

  function explain(error: unknown): void {
    const kind = refusalKind(error);
    if (kind === "account" || kind === "request") {
      changed = kind;
      void load();
    } else if (kind === "unknown-site") {
      preview = null;
      refused = "Cette application n'existe pas ou n'existe plus.";
    } else if (kind === "unknown-address") {
      preview = null;
      refused = "L'adresse de retour demandée n'est pas enregistrée pour cette application.";
    } else if (preview === null) {
      refused = refusalText(error, false);
      retryable = true;
    } else {
      failure = refusalText(error, asksRobot);
    }
  }

  async function answer(accepted: boolean): Promise<void> {
    if (asking === null || preview === null || busy || (accepted && !steady)) {
      return;
    }
    const mine = ++turn;
    busy = true;
    failure = null;
    changed = null;
    try {
      const outcome = await answerSignIn(asking, preview, {
        accepted,
        shareEmail: accepted && shareEmail,
        shareGuilds: accepted && shareGuilds,
        guildId: accepted && asksRobot ? chosen : null,
        permissions: accepted && asksRobot && !alreadyThere ? permissions : null,
      });
      if (mine !== turn) {
        return;
      }
      if (outcome.location !== undefined) {
        leaving = true;
        window.location.replace(outcome.location);
      } else if (outcome.installed_in !== undefined) {
        const id = outcome.installed_in;
        joined = { id, name: choices.find((choice) => choice.value === id)?.label ?? "votre serveur" };
      } else if (outcome.installed_for_you === true) {
        carried = true;
      } else {
        finish();
      }
    } catch (error) {
      if (mine === turn) {
        explain(error);
      }
    } finally {
      busy = false;
    }
  }

  function finish(guildId: string | null = null): void {
    turn += 1;
    history.replaceState(null, "", "/");
    onclose();
    if (guildId !== null) {
      void selectGuild(guildId);
    }
  }
</script>

{#snippet picture(source: string | null, name: string, small: boolean)}
  <span class="avatar" class:small aria-hidden="true">
    {#if source !== null}
      <img src={source} alt="" />
    {:else}
      {initials(name)}
    {/if}
  </span>
{/snippet}

{#if !$accountSwitcher}
  <div class="landing" data-testid="oauth-consent" data-rcord-protected="oauth-consent">
    <div class="card ui-glass" role="dialog" aria-modal="true" aria-labelledby="oauth-title" use:focusTrap>
      {#if user !== null}
        <div class="account" data-testid="oauth-account">
          {@render picture(face, user.display_name ?? user.username, true)}
          <span class="grow">Compte : <strong>{user.display_name ?? user.username}</strong> <span class="muted">@{user.username}</span></span>
          <button type="button" class="button-quiet compact" disabled={busy || leaving} onclick={() => accountSwitcher.set(true)} data-testid="oauth-switch">
            Changer de compte
          </button>
        </div>
      {/if}
      {#if changed !== null}
        <p class="ui-alert warning" role="status" data-testid="oauth-changed">
          {changed === "account" ? "Le compte a changé." : "Cette application vient de changer."} Relisez la demande avant de répondre.
        </p>
      {/if}
      {#if refused !== null}
        <h2 id="oauth-title">Connexion impossible</h2>
        <p class="ui-alert danger" role="alert" data-testid="oauth-refused">{refused}</p>
        <p class="ui-hint">rcord n'a rien envoyé au site qui a ouvert cette page.</p>
        <div class="actions">
          {#if retryable}
            <button type="button" class="button-primary" onclick={() => void load()} data-testid="oauth-retry">Réessayer</button>
          {/if}
          <button type="button" class="button-quiet" onclick={() => finish()} data-testid="oauth-leave">Ouvrir rcord</button>
        </div>
      {:else if preview === null}
        <h2 id="oauth-title">Demande de connexion</h2>
        <p class="ui-hint" role="status">Chargement de la demande…</p>
      {:else if joined !== null}
        <h2 id="oauth-title">{preview.name}</h2>
        <p class="lead" role="status" data-testid="oauth-joined">Le robot a rejoint <strong>{joined.name}</strong>.</p>
        <div class="actions">
          <button type="button" class="button-primary" onclick={() => finish(joined?.id ?? null)}>Ouvrir le serveur</button>
          <button type="button" class="button-quiet" onclick={() => finish()}>Fermer</button>
        </div>
      {:else if carried}
        <h2 id="oauth-title">{preview.name}</h2>
        <p class="lead" role="status" data-testid="oauth-carried">
          Cette application est installée pour vous : tapez « / » dans un salon, un message privé ou un groupe.
        </p>
        <div class="actions">
          <button type="button" class="button-primary" onclick={() => finish()} data-testid="oauth-carried-close">Ouvrir rcord</button>
        </div>
      {:else}
        {@render picture(icon, preview.name, false)}
        <h2 id="oauth-title">{preview.name}</h2>
        <p class="mark">
          {#if preview.verified}
            <span class="ui-badge success" data-testid="oauth-verified"><Icon name="verified" size={12} />Vérifiée par l'administration</span>
          {:else}
            <span class="ui-badge warning" data-testid="oauth-unverified">Non vérifiée par l'administration</span>
          {/if}
        </p>
        {#if preview.description}
          <p class="lead">{preview.description}</p>
        {/if}
        {#if preview.fault !== undefined}
          <p class="ui-alert danger" role="alert" data-testid="oauth-fault">{FAULTS[preview.fault]}</p>
          <p class="ui-hint">rcord n'a encore rien envoyé à ce site.</p>
        {/if}
        {#if preview.returns_to !== undefined}
          <div class="place">
            <span class="ui-label">Vous serez renvoyé vers</span>
            <strong class="host" data-testid="oauth-host">{place}</strong>
            <code data-testid="oauth-address">{preview.returns_to.uri}</code>
          </div>
        {/if}
        {#if preview.fault === undefined}
          {#if asksAccount}
            <section class="block" aria-labelledby="oauth-rights">
              <h3 id="oauth-rights">Ce que cette application pourra voir</h3>
              <p class="right" data-testid="oauth-identify">
                <Icon name="check" size={16} />Votre identifiant, vos noms, votre avatar et votre bannière
              </p>
              {#if has("email")}
                <RcordSwitch
                  bind:checked={shareEmail}
                  label="Votre adresse e-mail"
                  disabled={busy || leaving || preview.email === undefined || preview.sheltered}
                  testid="oauth-share-email"
                />
                {#if preview.email !== undefined && !preview.sheltered}
                  <p class="under" data-rcord-sensitive="personal" data-testid="oauth-email">{preview.email}</p>
                  <p class="under" data-testid="oauth-email-later">
                    Le site reçoit l'adresse de votre compte au moment où il la lit : si vous en changez, il pourra lire la nouvelle.
                  </p>
                {:else if !preview.sheltered}
                  <p class="under" data-testid="oauth-no-email">Vous n'avez pas d'adresse vérifiée : rien ne sera partagé.</p>
                {/if}
              {/if}
              {#if asksGuilds}
                <RcordSwitch
                  bind:checked={shareGuilds}
                  label="La liste de vos serveurs"
                  hint={guildsHint}
                  disabled={busy || leaving || preview.sheltered}
                  testid="oauth-share-guilds"
                />
              {/if}
              {#if preview.sheltered && (has("email") || asksGuilds)}
                <p class="ui-hint" data-testid="oauth-sheltered">
                  Votre compte est protégé : rcord ne partage ni votre adresse ni vos serveurs. L'application ne saura pas pourquoi.
                </p>
              {/if}
            </section>
          {/if}
          {#if preview.personal !== undefined}
            <section class="block" aria-labelledby="oauth-personal" data-testid="oauth-personal">
              <h3 id="oauth-personal">{preview.personal.installed === true ? "Déjà installée pour vous" : "L'installer pour vous"}</h3>
              <p class="ui-hint">
                Ses commandes vous suivent dans vos salons, vos messages privés et vos groupes. Ses réponses publiques portent
                « Utilisé par » et votre nom. À chaque commande, elle reçoit :
              </p>
              {#each RECEIVED as line (line)}
                <p class="right"><Icon name="check" size={16} />{line}</p>
              {/each}
              <p class="ui-hint">
                {NEVER_RECEIVED} Pour la retirer : Paramètres, Connexions & Applications autorisées.
              </p>
            </section>
          {/if}
          {#if asksRobot}
            <section class="block" aria-labelledby="oauth-robot">
              <h3 id="oauth-robot">Ajouter son robot à un serveur</h3>
              {#if free.length === 0}
                <p class="ui-empty" data-testid="oauth-no-guild">Aucun serveur possible : il vous faut la permission « Gérer le serveur »{asksAccount ? "." : ", et le robot ne doit pas déjà y être."}</p>
              {:else}
                <RcordSelect value={chosen} options={choices} label="Serveur" testid="oauth-guild" block onchange={(value: string) => (picked = value)} />
              {/if}
              {#if alreadyThere}
                <p class="ui-hint" data-testid="oauth-robot-there">Son robot est déjà dans ce serveur : ses permissions ne changent pas.</p>
              {:else if flags.length === 0}
                <p class="ui-hint">Il ne demande aucune permission particulière.</p>
              {:else}
                <p class="ui-hint">Décochez les permissions que vous ne voulez pas lui donner :</p>
                <div class="permissions" data-testid="oauth-permissions">
                  {#each flags as flag (flag.key)}
                    <label class="permission">
                      <input
                        type="checkbox"
                        checked={(permissions & flag.bit) !== 0}
                        disabled={busy || leaving}
                        data-testid={`oauth-permission-${flag.key}`}
                        onchange={(event) => (permissions = event.currentTarget.checked ? permissions | flag.bit : permissions & ~flag.bit)}
                      />
                      <span>{flag.label}</span>
                    </label>
                  {/each}
                </div>
              {/if}
              {#if robot?.reads_messages !== undefined}
                <p class="ui-hint" data-testid="oauth-robot-reading">
                  {robot.reads_messages
                    ? "Ce robot lit le texte et les fichiers de tous les messages des salons qu'il voit."
                    : "Dans un salon, ce robot ne lit que les messages qui le mentionnent. Son auteur peut demander à tout lire plus tard, sans nouvel accord de votre part."}
                </p>
              {/if}
            </section>
          {/if}
          <section class="block" aria-labelledby="oauth-never" data-testid="oauth-never">
            <h3 id="oauth-never">Avec votre compte, elle ne pourra pas</h3>
            <ul>
              {#each forbiddenTo(preview.personal !== undefined) as line (line)}
                <li><Icon name="close" size={16} />{line}</li>
              {/each}
            </ul>
          </section>
          {#if asksAccount}
            <p class="ui-hint">Vous pourrez retirer cet accès à tout moment : Paramètres, Connexions & Applications autorisées.</p>
          {/if}
        {/if}
        {#if failure !== null}
          <p class="ui-alert danger" role="alert" data-testid="oauth-error">{failure}</p>
        {/if}
        {#if leaving}
          <p class="ui-hint" role="status" data-testid="oauth-leaving">Retour vers {place}…</p>
        {/if}
        <div class="actions">
          {#if preview.fault !== undefined}
            {#if preview.returns_to !== undefined}
              <button type="button" class="button-ghost" disabled={busy || leaving} onclick={() => void answer(false)} data-testid="oauth-return">
                Retourner sur le site
              </button>
            {/if}
            <button type="button" class="button-quiet" disabled={busy || leaving} onclick={() => finish()}>Rester sur rcord</button>
          {:else}
            <button type="button" class="button-quiet" disabled={busy || leaving} onclick={() => void answer(false)} data-testid="oauth-refuse">
              Refuser
            </button>
            <button
              type="button"
              class="button-primary"
              aria-describedby="oauth-wait"
              disabled={!steady || busy || leaving || (asksRobot && chosen === "")}
              onclick={() => void answer(true)}
              data-testid="oauth-accept"
            >
              Autoriser
            </button>
            <span class="sr-only" id="oauth-wait">{steady ? "" : STEADY_REASON}</span>
          {/if}
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .landing {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-modal) + 16);
    display: flex;
    box-sizing: border-box;
    padding: 16px;
    overflow-y: auto;
    background-color: var(--overlay);
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    box-sizing: border-box;
    width: min(480px, 100%);
    margin: auto;
    padding: 20px;
    border-radius: var(--radius-xl);
    box-shadow: var(--shadow-lg);
    text-align: center;
  }
  .account {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    align-self: stretch;
    gap: 8px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border-subtle);
    font-size: 0.875rem;
    text-align: left;
  }
  .grow {
    flex: 1 1 160px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .muted,
  .lead,
  .under {
    color: var(--text-muted);
  }
  .avatar {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 64px;
    height: 64px;
    overflow: hidden;
    border-radius: 50%;
    background-color: var(--rcord-accent, var(--accent));
    color: var(--text-on-accent, #fff);
    font-size: 1.375rem;
    font-weight: 700;
  }
  .avatar.small {
    width: 32px;
    height: 32px;
    font-size: 0.8125rem;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  h2,
  h3,
  .mark,
  .lead,
  .right,
  .under {
    margin: 0;
    overflow-wrap: anywhere;
  }
  h2 {
    color: var(--text-strong);
    font-size: 1.25rem;
  }
  h3 {
    color: var(--text-strong);
    font-size: 0.9375rem;
  }
  .place,
  .block {
    display: flex;
    flex-direction: column;
    align-self: stretch;
    gap: 8px;
    text-align: left;
  }
  .place {
    gap: 4px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }
  .host {
    color: var(--text-strong);
    font-size: 1.25rem;
    overflow-wrap: anywhere;
  }
  .place code {
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
    white-space: normal;
  }
  .right,
  .block li {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    color: var(--text-normal);
    font-size: 0.875rem;
  }
  .under {
    font-size: 0.8125rem;
  }
  .block ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .permissions {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 4px 12px;
  }
  .permission {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
    font-size: 0.875rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-self: stretch;
    gap: 8px;
  }
  @media (max-width: 768px) {
    .landing {
      padding: 8px;
    }
    .permission {
      min-height: 44px;
    }
    .actions button {
      flex: 1 1 0;
      min-height: 44px;
    }
  }
</style>
