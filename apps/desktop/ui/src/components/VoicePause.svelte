<script lang="ts">
  import { app } from "../lib/store";
  import { disconnectVoice } from "../lib/sharedActions";
  import Icon from "./Icon.svelte";

  type Props = { banner?: boolean };

  let { banner = false }: Props = $props();

  const call = $derived($app.voice.guildId === null);
  const title = $derived(call ? "Appel suspendu" : "Vocal suspendu");
  const sharing = $derived($app.screenSharing || $app.cameraOn);
</script>

<section class="pause" class:banner aria-label={title} data-testid="voice-pause">
  <p class="title">
    <Icon name="alert" size={16} />
    <strong>{title}</strong>
  </p>
  <p class="body">
    Le serveur ne peut pas vérifier vos droits pour l'instant : le son et l'image sont coupés. Votre place est gardée et
    vous reviendrez automatiquement{sharing ? ", avec votre diffusion" : ""}.
  </p>
  <button type="button" class="button-quiet ui-compact" data-testid="voice-pause-leave" onclick={disconnectVoice}>
    {call ? "Quitter l'appel" : "Quitter le vocal"}
  </button>
</section>

<style>
  .pause {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 12px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    color: var(--rcord-text-normal);
  }
  .pause.banner {
    border: 1px solid var(--rcord-border-subtle);
    border-radius: 6px;
    background: var(--rcord-bg-secondary);
  }
  .title,
  .body {
    margin: 0;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--rcord-text-strong);
  }
  .body {
    font-size: var(--rcord-font-size-sm);
    line-height: 1.4;
    overflow-wrap: anywhere;
  }
  button {
    align-self: flex-start;
  }
  @media (max-width: 767px) {
    button {
      min-height: 44px;
    }
  }
</style>
