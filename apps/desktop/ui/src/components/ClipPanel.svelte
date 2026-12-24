<script lang="ts">
  import { loadActivity, onActivityPrefs, storeActivity } from "../lib/activityPrefs";
  import type { ClipPrefs } from "../lib/activityPrefs";
  import type { Id } from "../lib/api";
  import { clipStatus } from "../lib/clipState";
  import { SHARE_REFUSALS } from "../lib/clips/consent";
  import { displayName } from "../lib/format";
  import { app, findUser } from "../lib/store";
  import ClipList from "./ClipList.svelte";
  import Icon from "./Icon.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";

  type Props = { onclose: () => void; onopen: () => void };

  let { onclose, onopen }: Props = $props();

  let clips = $state<ClipPrefs>(loadActivity().clips);

  $effect(() => onActivityPrefs((next) => (clips = next.clips)));

  const status = $derived($clipStatus);
  const recording = $derived(status?.phase === "recording");
  const watched = $derived($app.watching.filter((entry) => entry.source === "screen").map((entry) => entry.userId));

  function patch(next: Partial<ClipPrefs>): void {
    const prefs = loadActivity();
    clips = storeActivity({ ...prefs, clips: { ...prefs.clips, ...next } }).clips;
  }

  function name(userId: Id): string {
    return $app.memberProfiles[userId]?.nick ?? displayName(findUser($app, userId), userId);
  }

  const summary = $derived.by((): string => {
    if (!clips.enabled) {
      return "Aucune image n'est gardée tant que les clips sont désactivés.";
    }
    if (status?.phase === "unsupported") {
      return "Ce navigateur ne sait pas enregistrer de clips : utilisez rcord pour Windows, Chrome ou Edge.";
    }
    if (status?.phase === "recording") {
      const whose = status.own ? "de votre partage" : `du partage de ${status.owner === null ? "ce participant" : name(status.owner)}`;
      return `Les ${status.seconds} dernières secondes ${whose} sont gardées dans la mémoire de cet appareil.`;
    }
    if (status?.phase === "waiting") {
      return "Le tampon démarre…";
    }
    if (status !== null && status.refusal !== null) {
      return SHARE_REFUSALS[status.refusal];
    }
    const refusing = watched.find((userId) => $app.voiceStates[userId]?.allowClips !== true);
    return refusing === undefined
      ? "Le tampon démarrera quand vous partagerez la fenêtre d'un jeu ou d'un logiciel depuis rcord pour Windows, ou quand vous regarderez un partage dont l'auteur autorise les clips."
      : `${name(refusing)} n'autorise pas les clips de ce partage, ou ce partage n'en permet pas (écran entier ou navigateur).`;
  });
  const voices = $derived.by((): string => {
    if (status === null || !recording) {
      return "";
    }
    const kept = status.voices.map((userId) => (userId === $app.user?.id ? "votre voix" : `voix de ${name(userId)}`));
    return `Son gardé : ${[...(kept.length === 0 ? ["aucune voix"] : kept), ...(status.sound ? ["son du partage"] : [])].join(", ")}.`;
  });

  async function capture(): Promise<void> {
    const { captureClip } = await import("../lib/clips/control");
    if (captureClip().ok) {
      onopen();
    }
  }
</script>

<section class="panel" aria-label="Clips vidéo" data-testid="clip-panel">
  <header>
    <Icon name="clip" size={16} />
    <strong>Clips vidéo</strong>
    <button type="button" class="icon-button" title="Revenir aux activités" data-testid="clip-panel-close" onclick={onclose}>
      <Icon name="close" size={14} />
      <span class="sr-only">Revenir aux activités</span>
    </button>
  </header>
  <RcordSwitch label="Activer les clips" checked={clips.enabled} testid="clip-panel-enabled" onchange={(on) => patch({ enabled: on })} />
  <RcordSwitch
    label="Autoriser les clips de mon partage"
    hint="Les personnes qui regardent votre partage peuvent en garder un extrait."
    checked={clips.allowMine}
    testid="clip-panel-allow"
    onchange={(on) => patch({ allowMine: on })}
  />
  <p class="ui-hint" role="status" data-testid="clip-state" data-phase={status?.phase ?? "off"}>{summary}</p>
  {#if recording}
    <p class="ui-hint" data-testid="clip-voices">{voices}</p>
    {#if status !== null && status.refusal !== null}
      <p class="ui-hint" data-testid="clip-own-refusal">Votre propre partage : {SHARE_REFUSALS[status.refusal]}</p>
    {/if}
  {/if}
  <button type="button" class="button-primary" data-testid="clip-capture" disabled={!recording} onclick={() => void capture()}>
    <Icon name="clip" size={16} />
    <span>Enregistrer un clip</span>
  </button>
  <ClipList {onopen} />
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--rcord-text-strong);
  }
  header strong {
    flex: 1;
  }
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
