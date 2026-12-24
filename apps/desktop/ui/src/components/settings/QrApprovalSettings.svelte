<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { qrApprove, qrCancel, qrScan } from "../../lib/accountApi";
  import type { QrScan } from "../../lib/accountApi";
  import { captureSlot } from "../../lib/captureSlot";
  import { formatDate } from "../../lib/format";
  import { describe } from "../../lib/store";
  import Icon from "../Icon.svelte";

  type Detector = { detect: (source: HTMLVideoElement) => Promise<{ rawValue: string }[]> };
  type DetectorClass = new (options: { formats: string[] }) => Detector;

  const QR_PREFIX = "rcord://qr-login/";
  const SCAN_INTERVAL_MS = 250;

  let code = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let pending = $state<QrScan | null>(null);
  let clock = $state(Math.floor(Date.now() / 1000));
  let scanning = $state(false);
  let video = $state<HTMLVideoElement | null>(null);
  const camera = captureSlot((stream) => stream.getTracks().forEach((track) => track.stop()));
  let scanTimer: ReturnType<typeof setInterval> | null = null;
  let ticker: ReturnType<typeof setInterval> | null = null;

  const detectorClass = (globalThis as { BarcodeDetector?: DetectorClass }).BarcodeDetector;
  const cameraReady =
    detectorClass !== undefined && typeof navigator !== "undefined" && navigator.mediaDevices !== undefined;
  const remaining = $derived(pending === null ? 0 : Math.max(0, pending.expires_at - clock));

  onDestroy(() => {
    stopCamera();
    stopTicker();
  });

  function tokenOf(raw: string): string {
    const value = raw.trim();
    return value.toLowerCase().startsWith(QR_PREFIX) ? value.slice(QR_PREFIX.length) : value;
  }

  function stopTicker(): void {
    if (ticker !== null) {
      clearInterval(ticker);
      ticker = null;
    }
  }

  function startTicker(): void {
    stopTicker();
    clock = Math.floor(Date.now() / 1000);
    ticker = setInterval(() => {
      clock = Math.floor(Date.now() / 1000);
      if (pending !== null && pending.expires_at <= clock) {
        pending = null;
        stopTicker();
        error = "Ce QR Code a expiré : demandez à l'autre appareil d'en générer un nouveau.";
      }
    }, 1000);
  }

  async function act(task: () => Promise<void>): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    error = null;
    notice = null;
    try {
      await task();
    } catch (cause) {
      error = describe(cause);
    } finally {
      busy = false;
    }
  }

  function inspect(raw: string): void {
    const token = tokenOf(raw);
    if (token === "") {
      return;
    }
    void act(async () => {
      pending = await qrScan(token);
      code = "";
      startTicker();
    });
  }

  function submit(event: SubmitEvent): void {
    event.preventDefault();
    inspect(code);
  }

  function approve(): void {
    const challenge = pending;
    if (challenge === null) {
      return;
    }
    void act(async () => {
      await qrApprove(challenge.challenge_id);
      pending = null;
      stopTicker();
      notice = "Connexion autorisée : l'autre appareil se connecte à votre compte.";
    });
  }

  function refuse(): void {
    const challenge = pending;
    if (challenge === null) {
      return;
    }
    void act(async () => {
      await qrCancel(challenge.challenge_id);
      pending = null;
      stopTicker();
      notice = "Demande refusée : l'autre appareil n'a pas été connecté.";
    });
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
    notice = null;
    let stream: MediaStream | null;
    try {
      stream = await camera.open(() =>
        navigator.mediaDevices.getUserMedia({ video: { facingMode: "environment" }, audio: false }),
      );
    } catch {
      error = "Caméra indisponible : autorisez l'accès ou collez le contenu du QR Code.";
      return;
    }
    if (stream === null) {
      return;
    }
    scanning = true;
    const detector = new detectorClass({ formats: ["qr_code"] });
    await tick();
    if (!scanning) {
      return;
    }
    if (video !== null) {
      video.srcObject = stream;
      void video.play().catch(() => undefined);
    }
    scanTimer = setInterval(() => {
      if (video === null || video.readyState < 2) {
        return;
      }
      void detector
        .detect(video)
        .then((found) => {
          const hit = found.find((entry) => entry.rawValue.toLowerCase().startsWith(QR_PREFIX));
          if (hit !== undefined && scanning) {
            stopCamera();
            inspect(hit.rawValue);
          }
        })
        .catch(() => undefined);
    }, SCAN_INTERVAL_MS);
  }
</script>

<section class="ui-section first" id="settings-anchor-qr-login" aria-labelledby="qr-approval-title" data-rcord-protected="qr-code">
  <h3 class="ui-section-title" id="qr-approval-title">Connecter un appareil par QR Code</h3>
  <p class="ui-hint">
    Sur l'autre appareil, choisissez « Se connecter avec un QR Code » sur l'écran de connexion, puis scannez le code
    affiché ou collez son contenu ici.
  </p>
  <p class="ui-alert warning" data-testid="qr-warning">
    <Icon name="alert" size={16} />
    <span>Ne validez jamais un QR Code envoyé par quelqu'un d'autre : il donnerait un accès complet à votre compte.</span>
  </p>
  {#if pending === null}
    <form class="scan" onsubmit={submit}>
      <label class="ui-form-label">
        Contenu du QR Code
        <input
          class="ui-field"
          type="text"
          name="qr-code"
          autocomplete="off"
          spellcheck="false"
          placeholder="rcord://qr-login/…"
          bind:value={code}
          disabled={busy}
          data-testid="qr-code-input"
        />
      </label>
      <div class="ui-actions">
        {#if cameraReady}
          <button
            type="button"
            class="button-secondary"
            onclick={() => (scanning ? stopCamera() : void startCamera())}
            data-testid="qr-camera"
          >
            <Icon name={scanning ? "camera-off" : "camera"} size={16} />
            {scanning ? "Arrêter la caméra" : "Scanner avec la caméra"}
          </button>
        {/if}
        <button type="submit" class="button-primary" disabled={busy || code.trim() === ""} data-testid="qr-code-submit">
          {busy ? "Vérification…" : "Vérifier"}
        </button>
      </div>
      {#if scanning}
        <video class="viewfinder" bind:this={video} muted playsinline aria-label="Aperçu de la caméra"></video>
      {/if}
    </form>
  {:else}
    <div class="request" data-testid="qr-request" role="group" aria-labelledby="qr-request-title">
      <p class="request-title" id="qr-request-title">Un appareil demande à se connecter à votre compte</p>
      <dl class="facts">
        <dt>Navigateur</dt>
        <dd data-testid="qr-request-browser">{pending.requester.browser}</dd>
        <dt>Adresse IP</dt>
        <dd data-rcord-sensitive="personal" data-testid="qr-request-ip">{pending.requester.ip_addr ?? "inconnue"}</dd>
        <dt>Agent utilisateur</dt>
        <dd class="agent">{pending.requester.user_agent ?? "inconnu"}</dd>
        <dt>Expire</dt>
        <dd class="countdown" data-testid="qr-request-countdown">dans {remaining} s ({formatDate(pending.expires_at)})</dd>
      </dl>
      <p class="ui-hint">Autorisez seulement si vous êtes devant cet appareil et que vous venez d'afficher ce QR Code.</p>
      <div class="ui-actions">
        <button type="button" class="button-secondary" onclick={refuse} disabled={busy} data-testid="qr-refuse">
          Refuser
        </button>
        <button type="button" class="button-primary" onclick={approve} disabled={busy} data-testid="qr-approve">
          {busy ? "Autorisation…" : "Autoriser la connexion"}
        </button>
      </div>
    </div>
  {/if}
  {#if error}
    <p class="ui-alert danger" role="alert" data-testid="qr-error">{error}</p>
  {/if}
  {#if notice}
    <p class="ui-alert success" role="status" data-testid="qr-notice">{notice}</p>
  {/if}
</section>

<style>
  .scan {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .viewfinder {
    width: min(320px, 100%);
    aspect-ratio: 1;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    object-fit: cover;
  }
  .request {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
  }
  .request-title {
    margin: 0;
    color: var(--text-strong);
    font-weight: 600;
  }
  .facts {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 4px 12px;
    margin: 0;
  }
  dt {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  dd {
    min-width: 0;
    margin: 0;
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  .agent {
    font-size: 0.8125rem;
  }
  .countdown {
    font-variant-numeric: tabular-nums;
  }
</style>
