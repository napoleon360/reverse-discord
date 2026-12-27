<script lang="ts">
  import type { Id } from "../lib/api";
  import { displayName } from "../lib/format";
  import { app, findUser } from "../lib/store";
  import type { LinkSample } from "../lib/voiceDiagnostics";
  import { sessionCode, sessionDigest, transportName } from "../lib/voiceStats";
  import type { EncryptionStatus } from "../lib/voiceStats";
  import CallProof from "./CallProof.svelte";
  import Icon from "./Icon.svelte";

  type Props = { samples: LinkSample[]; encryption: EncryptionStatus; onvoicesettings: () => void };

  type Print = {
    key: string;
    title: string;
    algorithm: string | null;
    local: string | null;
    remote: string | null;
    code: string | null;
  };

  const MODE_HELP = {
    SFU: "Votre voix part chiffrée vers le serveur vocal (SFU), qui la déchiffre puis la renvoie chiffrée à chaque participant.",
    P2P: "Votre voix part directement vers chaque participant, chiffrée de pair à pair ; le serveur ne fait que la signalisation.",
    Relais: "Votre voix passe par le relais WebSocket du serveur, qui la reçoit et la retransmet.",
  } as const;

  const SEALED_HELP = {
    SFU: "Votre son et votre image sont chiffrés sur cet appareil. Le serveur vocal (SFU) les relaie aux participants sans pouvoir les lire.",
    P2P: "Votre son est chiffré sur cet appareil et part directement vers chaque participant ; la caméra et l'écran passent, chiffrés eux aussi, par le relais du serveur.",
    Relais: "Votre son et votre image sont chiffrés sur cet appareil. Le relais WebSocket du serveur les retransmet aux participants sans pouvoir les lire.",
  } as const;

  let { samples, encryption, onvoicesettings }: Props = $props();

  let codes = $state<Record<string, string | null>>({});

  const mode = $derived(transportName($app.voice.mode, $app.voice.transport));
  const selfId = $derived($app.user?.id ?? null);
  const replayAllowed = $derived(selfId !== null && $app.voiceStates[selfId]?.allowReplay === true);
  const replayHolders = $derived(
    Object.values($app.voiceStates).filter(
      (presence) => presence.channelId === $app.voice.channelId && presence.allowReplay === true,
    ).length,
  );
  const clipsAllowed = $derived(selfId !== null && $app.voiceStates[selfId]?.allowClips === true);
  const prints = $derived(
    samples
      .filter((sample) => sample.security !== null)
      .map((sample): Print => {
        const key = sample.userId ?? "sfu";
        return {
          key,
          title: sample.userId === null ? "Serveur vocal (SFU)" : nameOf(sample.userId),
          algorithm: sample.security?.algorithm ?? null,
          local: sample.security?.localFingerprint ?? null,
          remote: sample.security?.remoteFingerprint ?? null,
          code: codes[key] ?? null,
        };
      }),
  );

  function nameOf(userId: Id): string {
    return $app.memberProfiles[userId]?.nick ?? displayName(findUser($app, userId), userId);
  }

  function short(print: string | null): string {
    if (print === null) {
      return "—";
    }
    const parts = print.split(":");
    return parts.length > 8 ? `${parts.slice(0, 4).join(":")}…${parts.slice(-4).join(":")}` : print;
  }

  const requested = new Set<string>();

  $effect(() => {
    for (const sample of samples) {
      const local = sample.security?.localFingerprint ?? null;
      const remote = sample.security?.remoteFingerprint ?? null;
      if (sample.userId === null || local === null || remote === null) {
        continue;
      }
      const key = sample.userId;
      const asked = `${key}|${local}|${remote}`;
      if (requested.has(asked)) {
        continue;
      }
      requested.add(asked);
      void sessionDigest(local, remote)
        .then((digest) => {
          codes = { ...codes, [key]: sessionCode(digest) };
        })
        .catch(() => {
          codes = { ...codes, [key]: null };
        });
    }
  });
</script>

<section class="block" aria-labelledby="privacy-mode-title">
  <h3 id="privacy-mode-title">Mode de transport</h3>
  <p class="mode" data-testid="privacy-mode" data-mode={mode ?? ""}>
    <strong>{mode ?? "En attente"}</strong>
  </p>
  <p class="help">{mode === null ? "La liaison vocale n'est pas encore établie." : ($app.voice.encrypted ? SEALED_HELP : MODE_HELP)[mode]}</p>
</section>

<section class="block" aria-labelledby="privacy-crypto-title">
  <h3 id="privacy-crypto-title">Chiffrement</h3>
  <p class="crypto {encryption.tone}" data-testid="privacy-encryption" data-tone={encryption.tone}>
    <Icon name={encryption.tone === "ok" ? "lock" : encryption.tone === "pending" ? "hourglass" : "alert"} size={14} />
    <span>{encryption.label}</span>
  </p>
  <p class="help">{encryption.detail}</p>
</section>

{#if $app.voice.encrypted === true}
  <CallProof />
  <section class="block" aria-labelledby="privacy-seen-title" data-testid="privacy-seen">
    <h3 id="privacy-seen-title">Ce que le serveur voit encore</h3>
    <ul class="seen">
      <li>Qui est dans l'appel, qui parle, qui partage, quand et combien de temps, mais pas ce qui est dit ou montré.</li>
      <li>La table de sons et les sons d'entrée : chaque appareil les joue sur demande du serveur.</li>
      <li>Le tableau blanc, les jeux et les activités : leur contenu passe par le serveur.</li>
      <li>Le visionnage commun : le serveur connaît la vidéo, et le site qui l'héberge voit chaque appareil.</li>
    </ul>
    <p class="help">
      Coupés dans un appel chiffré : les robots, musique comprise, qui n'entendent rien et ne sont pas entendus, et l'aperçu
      miniature d'un écran partagé.
    </p>
  </section>
{:else}
<section class="block" aria-labelledby="privacy-prints-title" data-rcord-protected="voice-code">
  <h3 id="privacy-prints-title">Empreintes de vérification</h3>
  {#if prints.length === 0}
    <p class="help" data-testid="privacy-prints-empty">
      {$app.voice.transport === "relay"
        ? "Le relais du serveur n'utilise pas DTLS : aucune empreinte à comparer."
        : "Aucune empreinte DTLS disponible pour l'instant."}
    </p>
  {:else}
    <ul class="prints" data-testid="privacy-prints">
      {#each prints as print (print.key)}
        <li data-testid={`privacy-print-${print.key}`}>
          <p class="who">{print.title}</p>
          {#if print.key !== "sfu"}
            <p class="code">
              <span class="key">Code de session</span>
              <strong data-testid={`privacy-code-${print.key}`}>{print.code ?? "calcul…"}</strong>
            </p>
          {/if}
          <p class="print">
            <span class="key">{print.algorithm ?? "empreinte"} distante</span>
            <code title={print.remote ?? ""}>{short(print.remote)}</code>
          </p>
          <p class="print">
            <span class="key">{print.algorithm ?? "empreinte"} locale</span>
            <code title={print.local ?? ""}>{short(print.local)}</code>
          </p>
        </li>
      {/each}
    </ul>
    <p class="help">
      Le code de session est le même des deux côtés quand personne ne s'interpose : comparez-le de vive voix ou
      par un autre canal.
    </p>
  {/if}
</section>
{/if}

<section class="block" aria-labelledby="privacy-replay-title">
  <h3 id="privacy-replay-title">Replay vocal et clips</h3>
  <p class="replay" data-testid="privacy-replay" data-allowed={replayAllowed}>
    <Icon name={replayAllowed ? "check" : "close"} size={14} />
    <span>{replayAllowed ? "Vous autorisez l'enregistrement de votre voix dans le Replay et les clips" : "Vous n'autorisez ni le Replay ni les clips de votre voix"}</span>
  </p>
  <p class="help">
    {replayHolders === 0
      ? "Personne dans ce salon n'autorise le Replay."
      : `${replayHolders} participant${replayHolders > 1 ? "s autorisent" : " autorise"} le Replay dans ce salon.`}
  </p>
  <p class="replay" data-testid="privacy-clips" data-allowed={clipsAllowed}>
    <Icon name={clipsAllowed ? "check" : "close"} size={14} />
    <span>{clipsAllowed ? "Vous autorisez les clips de votre partage d'écran" : "Vous n'autorisez pas les clips de votre partage d'écran"}</span>
  </p>
</section>

<button type="button" class="button-secondary ui-compact settings" data-testid="privacy-voice-settings" onclick={onvoicesettings}>
  <Icon name="settings" size={14} />
  <span>Paramètres Voix et vidéo</span>
</button>

<style>
  .seen {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding-left: 16px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: 1.45;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  h3 {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .mode,
  .crypto,
  .replay {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-normal);
  }
  .mode strong {
    color: var(--rcord-text-strong);
  }
  .crypto {
    font-weight: 600;
  }
  .crypto.ok {
    color: var(--rcord-text-success);
  }
  .crypto.warn {
    color: var(--rcord-text-warning);
  }
  .crypto.bad {
    color: var(--rcord-text-danger);
  }
  .help {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: 1.4;
  }
  .prints {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .prints li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px 8px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-inset);
  }
  .who {
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .code,
  .print {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    margin: 0;
    min-width: 0;
  }
  .code strong {
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.04em;
  }
  .key {
    flex: none;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
  code {
    overflow: hidden;
    color: var(--rcord-text-normal);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-2xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .settings {
    display: inline-flex;
    align-self: flex-start;
    align-items: center;
    gap: 6px;
  }
</style>
