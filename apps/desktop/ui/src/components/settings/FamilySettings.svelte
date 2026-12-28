<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";
  import type { Id } from "../../lib/api";
  import { captureSlot } from "../../lib/captureSlot";
  import {
    FAMILY_CODE_PREFIX,
    LOCK_LIMIT,
    NEVER_SHARED,
    SHARED,
    SHARED_PACE,
    acceptFamily,
    codeIssue,
    endFamily,
    familyChange,
    familyLinks,
    groupedCode,
    issueFamilyCode,
    joinFamily,
    lockProtection,
    withdrawFamilyCode,
  } from "../../lib/family";
  import type { FamilyCode, FamilyLink } from "../../lib/family";
  import { displayName, formatDate } from "../../lib/format";
  import { qrMatrix, qrPath } from "../../lib/qrcode";
  import { describeSafety } from "../../lib/safetyTexts";
  import { app } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import FamilyOverview from "./FamilyOverview.svelte";

  type Props = { onsafety?: () => void };

  type Detector = { detect: (source: HTMLVideoElement) => Promise<{ rawValue: string }[]> };
  type DetectorClass = new (options: { formats: string[] }) => Detector;

  let { onsafety }: Props = $props();

  const SCAN_INTERVAL_MS = 250;
  const QR_PIXELS = 208;

  let links = $state<FamilyLink[] | null>(null);
  let loadError = $state<string | null>(null);
  let code = $state<FamilyCode | null>(null);
  let typed = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let breaking = $state<Id | null>(null);
  let shown = $state<Id | null>(null);
  let clock = $state(Math.floor(Date.now() / 1000));
  let scanning = $state(false);
  let video = $state<HTMLVideoElement | null>(null);
  let scanTimer: ReturnType<typeof setInterval> | null = null;
  let turn = 0;
  let connected = true;

  const online = $derived($app.gatewayStatus === "online");

  const camera = captureSlot((stream) => stream.getTracks().forEach((track) => track.stop()));
  const detectorClass = (globalThis as { BarcodeDetector?: DetectorClass }).BarcodeDetector;
  const cameraReady =
    detectorClass !== undefined && typeof navigator !== "undefined" && navigator.mediaDevices !== undefined;

  const isParent = $derived((links ?? []).some((link) => link.role === "parent"));
  const isYouth = $derived((links ?? []).some((link) => link.role === "youth"));
  const remaining = $derived(code === null ? 0 : Math.max(0, code.expires_at - clock));
  const picture = $derived.by(() => {
    try {
      return code === null ? null : qrPath(qrMatrix(code.qr_text));
    } catch {
      return null;
    }
  });

  const ticker = setInterval(() => {
    clock = Math.floor(Date.now() / 1000);
    if (code !== null && code.expires_at <= clock) {
      code = null;
      notice = "Ce code a expiré : créez-en un nouveau.";
    }
  }, 1000);

  onDestroy(() => {
    clearInterval(ticker);
    stopCamera();
  });

  async function load(): Promise<void> {
    turn += 1;
    const mine = turn;
    loadError = null;
    try {
      const listed = await familyLinks();
      if (mine === turn) {
        links = listed;
        if (code !== null && listed.some((link) => link.role === "youth" && link.accepted_at === null)) {
          code = null;
        }
      }
    } catch (failure) {
      if (mine === turn) {
        loadError = describeSafety(failure);
      }
    }
  }

  $effect(() => {
    void $familyChange.turn;
    untrack(() => {
      if ($familyChange.ended && links !== null) {
        links = links.filter((link) => link.id !== $familyChange.linkId);
      }
      void load();
    });
  });

  $effect(() => {
    if (online && !connected) {
      void load();
    }
    connected = online;
  });

  async function act(task: () => Promise<void>, done: string | null): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    error = null;
    notice = null;
    try {
      await task();
      notice = done;
    } catch (failure) {
      error = describeSafety(failure);
    } finally {
      busy = false;
      breaking = null;
    }
    await load();
  }

  function create(): void {
    void act(async () => {
      code = await issueFamilyCode();
    }, null);
  }

  function withdraw(): void {
    void act(async () => {
      await withdrawFamilyCode();
      code = null;
    }, "Le code est annulé.");
  }

  function ask(raw: string): void {
    error = codeIssue(raw);
    if (error === null) {
      void act(async () => {
        await joinFamily(raw.trim());
        typed = "";
      }, "Demande envoyée : le lien commencera quand l'adolescent l'aura acceptée sur son compte.");
    }
  }

  function submit(event: SubmitEvent): void {
    event.preventDefault();
    ask(typed);
  }

  function cut(link: FamilyLink): void {
    if (breaking !== link.id) {
      breaking = link.id;
      return;
    }
    void act(() => endFamily(link.id), link.accepted_at === null ? "La demande est retirée." : "Le lien est rompu, l'autre personne en est avertie.");
  }

  async function copyCode(): Promise<void> {
    try {
      await navigator.clipboard.writeText(code?.code ?? "");
      notice = "Code copié : collez-le seulement sur l'appareil du parent.";
    } catch {
      error = "Copie refusée par le navigateur : recopiez le code à la main.";
    }
  }

  function stopCamera(): void {
    if (scanTimer !== null) {
      clearInterval(scanTimer);
      scanTimer = null;
    }
    camera.close();
    scanning = false;
  }

  async function startCamera(): Promise<void> {
    if (detectorClass === undefined || scanning) {
      return;
    }
    error = null;
    let stream: MediaStream | null;
    try {
      stream = await camera.open(() =>
        navigator.mediaDevices.getUserMedia({ video: { facingMode: "environment" }, audio: false }),
      );
    } catch {
      error = "Caméra indisponible : autorisez l'accès, ou collez le code.";
      return;
    }
    if (stream === null) {
      return;
    }
    scanning = true;
    const detector = new detectorClass({ formats: ["qr_code"] });
    await tick();
    if (!scanning || video === null) {
      return;
    }
    video.srcObject = stream;
    void video.play().catch(() => undefined);
    scanTimer = setInterval(() => {
      if (video === null || video.readyState < 2) {
        return;
      }
      void detector
        .detect(video)
        .then((found) => {
          const hit = found.find((entry) => entry.rawValue.startsWith(FAMILY_CODE_PREFIX));
          if (hit !== undefined && scanning) {
            stopCamera();
            ask(hit.rawValue);
          }
        })
        .catch(() => undefined);
    }, SCAN_INTERVAL_MS);
  }
</script>

{#snippet bounds()}
  <div class="bounds">
    <div>
      <h5>Ce que le parent verra : aujourd'hui et les 7 jours d'avant</h5>
      <ul data-testid="family-shared">
        {#each SHARED as line (line)}<li>{line}</li>{/each}
      </ul>
      <p class="ui-hint" data-testid="family-pace">{SHARED_PACE}</p>
    </div>
    <div>
      <h5>Ce qu'il ne verra jamais</h5>
      <ul>
        {#each NEVER_SHARED as line (line)}<li>{line}</li>{/each}
      </ul>
    </div>
  </div>
{/snippet}

<div class="family" data-rcord-protected="family">
  <section class="ui-section" aria-labelledby="family-title">
    <h3 class="ui-section-title" id="family-title">Espace Famille</h3>
    <p class="ui-hint">
      Un parent et un adolescent relient leurs comptes, d'un commun accord. Le parent lit un résumé de l'activité, jamais les
      messages ; l'adolescent voit le même résumé, au mot près. Chacun peut rompre le lien quand il veut.
    </p>
    <p class="ui-hint" data-testid="family-lock-limit">{LOCK_LIMIT}</p>
  </section>

  {#if error !== null}
    <p class="ui-alert danger" role="alert" data-testid="family-error">{error}</p>
  {/if}
  {#if notice !== null}
    <p class="ui-alert success" role="status" data-testid="family-notice">{notice}</p>
  {/if}

  {#if loadError !== null}
    <p class="ui-alert danger" role="alert" data-testid="family-load-error">{loadError}</p>
    <button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button>
  {:else if links === null}
    <p class="ui-hint" role="status">Chargement de vos liens…</p>
  {:else}
    {#each links as link (link.id)}
      {@const name = displayName(link.other)}
      <section class="ui-section link" aria-label={`Lien avec ${name}`} data-testid="family-link" data-role={link.role} data-active={link.accepted_at !== null}>
        <header>
          <Icon name="users" size={18} />
          <strong class="who">{name}</strong>
          <span class="state">
            {link.accepted_at === null
              ? link.role === "youth"
                ? "attend votre réponse"
                : "n'a pas encore accepté"
              : link.role === "youth"
                ? "parent lié"
                : "adolescent lié"}
          </span>
        </header>
        {#if link.accepted_at === null && link.role === "youth"}
          <p>
            <strong>{name}</strong> demande à devenir votre parent lié. Rien n'est partagé tant que vous n'acceptez pas. Vérifiez
            que c'est bien cette personne, et lisez la liste avant de répondre.
          </p>
          {@render bounds()}
          <div class="ui-actions">
            <button type="button" class="button-secondary" disabled={busy} data-testid="family-refuse" onclick={() => void act(() => endFamily(link.id), "Demande refusée.")}>
              Refuser
            </button>
            <button type="button" class="button-primary" disabled={busy} data-testid="family-accept" onclick={() => void act(() => acceptFamily(link.id), "Le lien est actif.")}>
              J'accepte de partager ce résumé
            </button>
          </div>
        {:else if link.accepted_at === null}
          <p class="ui-hint">Demande envoyée le {formatDate(link.created_at)} ; sans réponse, elle expire au bout de 24 heures.</p>
          <div class="ui-actions">
            <button type="button" class="button-quiet" disabled={busy} data-testid="family-end" onclick={() => cut(link)}>
              {breaking === link.id ? "Confirmer le retrait" : "Retirer la demande"}
            </button>
          </div>
        {:else}
          <p class="ui-hint">Lien actif depuis le {formatDate(link.accepted_at)}.</p>
          {#if link.role === "parent"}
            <FamilyOverview linkId={link.id} />
            {#key `${link.locked}:${busy}`}
              <RcordSwitch
                checked={link.locked}
                label="Verrouiller la protection du compte"
                hint="Possible quand le compte de l'adolescent est protégé : il ne peut plus retirer cette protection tant que le lien existe."
                disabled={busy}
                testid="family-lock"
                onchange={(on) => void act(() => lockProtection(link.id, on), on ? "La protection est verrouillée." : "Le verrou est levé.")}
              />
            {/key}
          {:else}
            <p>{link.locked ? `${name} a verrouillé la protection de votre compte.` : "La protection de votre compte n'est pas verrouillée."}</p>
            <div class="ui-actions">
              <button type="button" class="button-quiet" aria-expanded={shown === link.id} data-testid="family-see" onclick={() => (shown = shown === link.id ? null : link.id)}>
                {shown === link.id ? "Masquer le résumé partagé" : "Voir ce que cette personne voit"}
              </button>
            </div>
            {#if shown === link.id}
              <FamilyOverview linkId={link.id} />
            {/if}
          {/if}
          <div class="ui-actions">
            <button type="button" class="button-danger" disabled={busy} data-testid="family-end" onclick={() => cut(link)}>
              {breaking === link.id ? "Confirmer : rompre et prévenir l'autre personne" : "Rompre le lien"}
            </button>
          </div>
        {/if}
      </section>
    {/each}

    {#if !isParent}
      <section class="ui-section" aria-labelledby="family-youth-title">
        <h4 class="ui-section-title" id="family-youth-title">Je suis l'adolescent</h4>
        {#if code === null}
          <p class="ui-hint">
            Créez un code, puis montrez-le à votre parent. Il sert une seule fois et dure 10 minutes ; il ne partage rien : vous
            devrez encore accepter la demande.
          </p>
          <div class="ui-actions">
            <button type="button" class="button-primary" disabled={busy} data-testid="family-create" onclick={create}>Créer un code</button>
            {#if onsafety !== undefined && $app.safety?.protected !== true}
              <button type="button" class="button-quiet" onclick={onsafety}>Protéger mon compte</button>
            {/if}
          </div>
        {:else}
          <div class="code" data-rcord-sensitive="personal">
            {#if picture !== null}
              <svg class="qr" role="img" aria-label="QR code famille à scanner par le parent" viewBox={picture.viewBox} width={QR_PIXELS} height={QR_PIXELS} data-testid="family-qr">
                <rect width={picture.size} height={picture.size} fill="#fff" />
                <path d={picture.d} fill="#000" shape-rendering="crispEdges" />
              </svg>
            {/if}
            <div class="code-text">
              <code data-testid="family-code">{groupedCode(code.code)}</code>
              <p class="ui-hint" data-testid="family-countdown">Valable encore {Math.floor(remaining / 60)} min {String(remaining % 60).padStart(2, "0")} s</p>
              <div class="ui-actions">
                <button type="button" class="button-secondary" onclick={() => void copyCode()}>Copier</button>
                <button type="button" class="button-quiet" disabled={busy} data-testid="family-withdraw" onclick={withdraw}>Annuler ce code</button>
              </div>
            </div>
          </div>
        {/if}
      </section>
    {/if}

    {#if !isYouth}
      <section class="ui-section" aria-labelledby="family-parent-title">
        <h4 class="ui-section-title" id="family-parent-title">Je suis le parent</h4>
        {#if $app.safety?.protected === true}
          <p class="ui-hint" data-testid="family-parent-closed">Un compte protégé ne peut pas devenir parent.</p>
        {:else}
          <form class="join" onsubmit={submit}>
            <label class="ui-form-label">
              Code affiché sur l'appareil de l'adolescent
              <input class="ui-field" type="text" autocomplete="off" spellcheck="false" maxlength="120" bind:value={typed} disabled={busy} data-testid="family-code-input" />
            </label>
            <div class="ui-actions">
              {#if cameraReady}
                <button type="button" class="button-secondary" data-testid="family-camera" onclick={() => (scanning ? stopCamera() : void startCamera())}>
                  <Icon name={scanning ? "camera-off" : "camera"} size={16} />
                  {scanning ? "Arrêter la caméra" : "Scanner avec la caméra"}
                </button>
              {/if}
              <button type="submit" class="button-primary" disabled={busy || typed.trim() === ""} data-testid="family-join">Envoyer la demande</button>
            </div>
            {#if scanning}
              <video class="viewfinder" bind:this={video} muted playsinline aria-label="Aperçu de la caméra"></video>
            {/if}
          </form>
        {/if}
      </section>
    {/if}
  {/if}
</div>

<style>
  .family {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  p {
    margin: 0;
  }
  .link,
  .join {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .who {
    min-width: 0;
    color: var(--text-strong);
    overflow-wrap: anywhere;
  }
  .state {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .bounds {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(240px, 100%), 1fr));
    gap: 12px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .bounds .ui-hint {
    margin-top: 8px;
  }
  h5 {
    margin: 0 0 4px;
    color: var(--text-strong);
    font-size: 0.8125rem;
  }
  ul {
    margin: 0;
    padding-left: 18px;
    font-size: 0.875rem;
  }
  .code {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
  }
  .qr {
    flex: none;
    max-width: 100%;
    height: auto;
    padding: 8px;
    border-radius: var(--radius-md);
    background-color: var(--qr-bg);
  }
  .code-text {
    display: flex;
    flex: 1 1 200px;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  code {
    color: var(--text-strong);
    font-size: 0.875rem;
    overflow-wrap: anywhere;
  }
  .viewfinder {
    width: min(320px, 100%);
    aspect-ratio: 1;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    object-fit: cover;
  }
</style>
