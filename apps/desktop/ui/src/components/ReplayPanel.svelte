<script lang="ts">
  import type { Id } from "../lib/api";
  import { displayName } from "../lib/format";
  import { replayWanted } from "../lib/replayPrefs";
  import { app, findUser } from "../lib/store";
  import { replayPrefs, setReplayPrefs } from "../lib/voiceExtras";
  import Icon from "./Icon.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";

  type Props = { channelId: Id; onclose: () => void };

  let { channelId, onclose }: Props = $props();

  let busy = $state(false);
  let notice = $state<string | null>(null);

  const selfId = $derived($app.user?.id ?? null);
  const wanted = $derived(replayWanted($replayPrefs, channelId));
  const granted = $derived(selfId !== null && $app.voiceStates[selfId]?.allowReplay === true);
  const holders = $derived(
    Object.entries($app.voiceStates)
      .filter(([, presence]) => presence.channelId === channelId && presence.allowReplay === true)
      .map(([userId]) => userId),
  );

  function name(userId: Id): string {
    return userId === selfId ? "Vous" : displayName(findUser($app, userId), userId);
  }

  async function save(target: "download" | "share"): Promise<void> {
    busy = true;
    notice = null;
    try {
      const { saveReplay } = await import("../lib/replayControl");
      const saved = await saveReplay(target);
      notice =
        saved === null
          ? target === "share"
            ? "Aucun salon texte où partager le replay"
            : "Le tampon est encore vide"
          : `${saved.fileName} · ${Math.round(saved.seconds)} s · ${saved.sources} voix${saved.sharedIn === null ? "" : " · partagé"}`;
    } catch (failure) {
      notice =
        failure instanceof Error && failure.name === "ReplayRefused"
          ? failure.message
          : `Le replay n'a pas pu être ${target === "share" ? "partagé" : "enregistré"}`;
    } finally {
      busy = false;
    }
  }
</script>

<section class="replay" aria-label="Replay vocal" data-testid="replay-panel">
  <header>
    <Icon name="replay" size={16} />
    <strong>Replay vocal · 30 s</strong>
    <button type="button" class="close" aria-label="Fermer le replay" onclick={onclose}>
      <Icon name="close" size={14} />
    </button>
  </header>
  {#if $replayPrefs.renew === true}
    <p class="ui-alert warning" role="status" data-testid="replay-renew">
      Cet accord couvre désormais aussi les clips vidéo, jusqu'à 60 secondes. Il a été remis à zéro : redonnez-le si vous
      le souhaitez.
    </p>
  {/if}
  <RcordSwitch
    label="Activer le Replay dans ce salon"
    hint="Tampon local de 30 secondes, et jusqu'à 60 secondes dans les clips vidéo, seulement avec les voix des participants qui l'ont aussi activé."
    checked={wanted}
    testid="replay-channel-toggle"
    onchange={(on) => setReplayPrefs({ channel: { id: channelId, wanted: on } })}
  />
  {#if holders.length > 0}
    <p class="holders" data-testid="replay-holders">Tampon actif chez : {holders.map(name).join(", ")}</p>
  {/if}
  <div class="actions">
    <button
      type="button"
      class="button-primary"
      data-testid="replay-save"
      disabled={!granted || busy}
      onclick={() => void save("download")}
    >
      <Icon name="download" size={14} />
      <span>Sauvegarder les 30 dernières secondes</span>
    </button>
    <button
      type="button"
      class="button-secondary"
      data-testid="replay-share"
      disabled={!granted || busy}
      onclick={() => void save("share")}
    >
      <Icon name="upload" size={14} />
      <span>Partager dans le salon texte</span>
    </button>
  </div>
  {#if notice}
    <p class="notice" role="status" data-testid="replay-notice">{notice}</p>
  {/if}
</section>

<style>
  .replay {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 8px;
    padding: 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--bg-secondary);
  }
  header {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-strong);
    font-size: 0.8125rem;
  }
  header strong {
    flex: 1;
  }
  .close {
    display: inline-flex;
    padding: 4px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .holders,
  .notice {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .actions button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
</style>
