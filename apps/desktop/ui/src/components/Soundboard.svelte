<script lang="ts">
  import type { GuildSound, Id } from "../lib/api";
  import { MANAGE_GUILD, grants } from "../lib/permissions";
  import { BUILTIN_SOUNDS, SOUND_ACCEPT, SOUND_MAX_BYTES } from "../lib/soundboard";
  import { app, guildPermissions } from "../lib/store";
  import { canPlaySounds, playSound } from "../lib/lateActions";
  import { addSound, removeSound } from "../lib/guildActions";
  import { loadSounds } from "../lib/sharedActions";
  import Icon from "./Icon.svelte";

  type Props = { guildId: Id | null; manage?: boolean };

  let { guildId, manage = false }: Props = $props();

  let busy = $state<string | null>(null);
  let adding = $state(false);
  let file = $state<File | null>(null);
  let name = $state("");
  let emoji = $state("");
  let volume = $state(100);
  let fileInput = $state<HTMLInputElement | null>(null);
  let problem = $state<string | null>(null);

  const ready = $derived(canPlaySounds($app));
  const sounds = $derived<GuildSound[]>(guildId === null ? [] : ($app.soundboard.sounds[guildId] ?? []));
  const loading = $derived(guildId !== null && $app.soundboard.loading[guildId] === true);
  const selfId = $derived($app.user?.id ?? null);
  const manages = $derived(
    guildId !== null && guildId === $app.activeGuildId && grants(guildPermissions($app), MANAGE_GUILD),
  );

  let loadedFor: Id | null = null;

  $effect(() => {
    const target = guildId;
    if (target !== null && target !== loadedFor) {
      loadedFor = target;
      void loadSounds(target);
    }
  });

  async function play(key: string, choice: Parameters<typeof playSound>[0]): Promise<void> {
    if (busy !== null || !ready) {
      return;
    }
    busy = key;
    await playSound(choice);
    busy = null;
  }

  function pick(event: Event): void {
    const chosen = (event.currentTarget as HTMLInputElement).files?.[0] ?? null;
    problem = null;
    if (chosen !== null && chosen.size > SOUND_MAX_BYTES) {
      problem = "Le fichier dépasse 512 Kio";
      file = null;
      return;
    }
    file = chosen;
    if (chosen !== null && name.trim() === "") {
      name = chosen.name.replace(/\.[^.]+$/, "").slice(0, 32);
    }
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (guildId === null || file === null || name.trim() === "" || adding) {
      return;
    }
    adding = true;
    const added = await addSound(guildId, file, name.trim(), emoji, volume / 100);
    adding = false;
    if (added) {
      file = null;
      name = "";
      emoji = "";
      volume = 100;
      if (fileInput !== null) {
        fileInput.value = "";
      }
    }
  }

  function removable(sound: GuildSound): boolean {
    return manages || sound.uploader_id === selfId;
  }
</script>

<section class="soundboard" data-testid="soundboard" aria-label="Soundboard" data-ready={ready}>
  {#if manage}
    <p class="hint">
      Les sons se jouent depuis le dock vocal, une fois dans un salon ; ici, ajoutez ou retirez ceux
      du serveur.
    </p>
  {:else}
    {#if !ready}
      <p class="hint" data-testid="soundboard-blocked">Activez le micro et le son pour jouer un son.</p>
    {/if}
    <p class="ui-label">Sons intégrés</p>
    <div class="grid">
      {#each BUILTIN_SOUNDS as sound (sound.key)}
        <button
          type="button"
          class="sound"
          data-testid={`sound-builtin-${sound.key}`}
          title={sound.name}
          disabled={!ready || busy !== null}
          aria-busy={busy === sound.key}
          onclick={() => void play(sound.key, { builtin: sound.key })}
        >
          <span class="emoji" aria-hidden="true">{sound.emoji}</span>
          <span class="name">{sound.name}</span>
        </button>
      {/each}
    </div>
  {/if}
  {#if guildId !== null}
    <p class="ui-label">Sons du serveur</p>
    {#if loading && sounds.length === 0}
      <p class="hint">Chargement…</p>
    {:else if sounds.length === 0}
      <p class="hint" data-testid="soundboard-empty">Aucun son sur ce serveur.</p>
    {/if}
    <div class="grid">
      {#each sounds as sound (sound.id)}
        <span class="slot">
          <button
            type="button"
            class="sound"
            data-testid={`sound-${sound.id}`}
            title={`${sound.name} · ${(sound.duration_ms / 1000).toFixed(1)} s`}
            disabled={!ready || busy !== null}
            aria-busy={busy === sound.id}
            onclick={() => void play(sound.id, { sound })}
          >
            <span class="emoji" aria-hidden="true">{#if sound.emoji}{sound.emoji}{:else}<Icon name="volume" size={18} />{/if}</span>
            <span class="name">{sound.name}</span>
          </button>
          {#if removable(sound)}
            <button
              type="button"
              class="icon-button remove"
              data-testid={`sound-delete-${sound.id}`}
              title={`Supprimer ${sound.name}`}
              onclick={() => guildId !== null && void removeSound(guildId, sound.id)}
            >
              <Icon name="trash" size={12} />
              <span class="sr-only">Supprimer {sound.name}</span>
            </button>
          {/if}
        </span>
      {/each}
    </div>
    {#if manages}
      <form class="upload" data-testid="sound-upload" onsubmit={(event) => void submit(event)}>
        <label class="field">
          Fichier (WAV, MP3, OGG · 5 s, 512 Kio au plus)
          <input
            bind:this={fileInput}
            class="ui-field"
            type="file"
            accept={SOUND_ACCEPT}
            data-testid="sound-file"
            onchange={pick}
          />
        </label>
        <div class="pair">
          <label class="field">
            Nom
            <input class="ui-field" type="text" maxlength="32" bind:value={name} data-testid="sound-name" />
          </label>
          <label class="field emoji-field">
            Emoji
            <input class="ui-field" type="text" maxlength="16" bind:value={emoji} data-testid="sound-emoji" />
          </label>
        </div>
        <label class="field">
          Volume : {volume} %
          <input type="range" min="0" max="100" step="5" bind:value={volume} data-testid="sound-volume" />
        </label>
        {#if problem !== null}
          <p class="hint error" role="alert">{problem}</p>
        {/if}
        <button
          type="submit"
          class="button-primary"
          data-testid="sound-add"
          disabled={file === null || name.trim() === "" || adding}
        >
          <Icon name="upload" size={14} />
          {adding ? "Envoi…" : "Ajouter le son"}
        </button>
      </form>
    {/if}
  {:else}
    <p class="hint">Dans un appel privé, seuls les sons intégrés sont disponibles.</p>
  {/if}
</section>

<style>
  .soundboard {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
    font-size: 0.75rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(5.5rem, 1fr));
    gap: 4px;
  }
  .slot {
    position: relative;
    display: flex;
  }
  .sound {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 4px;
    min-width: 0;
    min-height: 2rem;
    padding: 4px 6px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-sm);
    background-color: var(--bg-floating);
    color: var(--text-normal);
    font-size: 0.6875rem;
    text-align: left;
    cursor: pointer;
    transition:
      border-color var(--transition),
      background-color var(--transition);
  }
  .sound:hover:not(:disabled) {
    border-color: var(--emerald);
  }
  .sound:disabled {
    cursor: not-allowed;
    opacity: 0.55;
  }
  .sound[aria-busy="true"] {
    border-color: var(--emerald);
    background-color: var(--bg-success-soft);
  }
  .emoji {
    display: inline-flex;
    flex: none;
    align-items: center;
    font-size: 0.9375rem;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .remove {
    position: absolute;
    top: -6px;
    right: -6px;
    width: 1.25rem;
    height: 1.25rem;
    border-radius: 50%;
    background-color: var(--bg-floating);
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
  }
  .hint.error {
    color: var(--text-danger);
  }
  .upload {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pair {
    display: flex;
    gap: 6px;
  }
  .field {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    color: var(--text-muted);
    font-weight: 600;
  }
  .emoji-field {
    flex: 0 0 4.5rem;
  }
  @media (max-width: 767px) {
    .sound {
      min-height: 2.75rem;
    }
    .remove {
      width: 2rem;
      height: 2rem;
    }
  }
</style>
