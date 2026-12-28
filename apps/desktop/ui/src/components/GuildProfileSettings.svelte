<script lang="ts">
  import { formatField } from "../lib/formatAction";
  import { onMount } from "svelte";
  import { idSegment, request } from "../lib/api";
  import type { GuildProfilePatch, GuildSound, Id } from "../lib/api";
  import { listSounds } from "../lib/apiExtra";
  import { entranceKey, entranceOfKey, readEntrance } from "../lib/identityDraft";
  import { BUILTIN_SOUNDS } from "../lib/soundboard";
  import { hexOf, parseHex } from "../lib/accent";
  import { accentColor, avatarPicture, displayName, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { app } from "../lib/store";
  import { changeGuildAvatar, fetchGuildProfile, saveGuildProfile } from "../lib/guildActions";
  import { pushToast } from "../lib/toasts";
  import { readCosmetics } from "../lib/cosmeticIds";
  import { cosmeticsOf, draftOf } from "../lib/cosmeticDraft";
  import type { CosmeticDraft } from "../lib/cosmeticDraft";
  import type { CropResult } from "../lib/crop";
  import CosmeticsEditor from "./settings/CosmeticsEditor.svelte";
  import Icon from "./Icon.svelte";
  import PublicName from "./PublicName.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";

  type Props = { guildId: Id };

  const NICK_MAX = 32;
  const BIO_MAX = 190;
  const IMAGE_TYPES = "image/png,image/jpeg,image/gif,image/webp";
  const DEFAULT_ACCENT = "#6366f1";

  let { guildId }: Props = $props();

  let nick = $state("");
  let bio = $state("");
  let accent = $state(DEFAULT_ACCENT);
  let accentEnabled = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let loaded = $state(false);
  let draft = $state<CosmeticDraft>(draftOf(null));
  let cropping = $state<File | null>(null);
  let sounds = $state<GuildSound[]>([]);
  let entrance = $state("none");
  let entranceBase = $state("none");
  let entranceBusy = $state(false);
  let entranceNotice = $state<string | null>(null);
  let entranceFailure = $state<string | null>(null);

  const entranceOptions = $derived([
    { key: "none", label: "Comme votre profil principal" },
    ...BUILTIN_SOUNDS.map((sound) => ({ key: `builtin:${sound.key}`, label: `${sound.emoji} ${sound.name}` })),
    ...sounds.map((sound) => ({ key: `sound:${sound.id}`, label: `${sound.emoji ?? "🔊"} ${sound.name}` })),
  ]);

  const profile = $derived($app.memberProfiles[$app.user?.id ?? ""] ?? null);
  const picture = $derived(
    avatarPicture(profile?.avatar_url ?? $app.user?.avatar_url, { motion: $motion, always: true }),
  );
  const shownName = $derived(nick.trim() === "" ? displayName($app.user) : nick.trim());

  onMount(() => {
    void load();
  });

  async function load(): Promise<void> {
    const outcome = await fetchGuildProfile(guildId);
    if (outcome.ok) {
      nick = outcome.value.nick ?? "";
      bio = outcome.value.bio ?? "";
      accentEnabled = outcome.value.accent_color !== null;
      accent = outcome.value.accent_color === null ? DEFAULT_ACCENT : hexOf(outcome.value.accent_color);
      draft = draftOf(readCosmetics(outcome.value));
      entrance = entranceKey(readEntrance((outcome.value as unknown as Record<string, unknown>).entrance_sound));
      entranceBase = entrance;
      loaded = true;
      void listSounds(guildId)
        .then((list) => {
          sounds = list;
        })
        .catch(() => undefined);
    } else {
      error = outcome.error;
    }
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy) {
      return;
    }
    const patch: GuildProfilePatch = {
      nick: nick.trim() === "" ? null : nick.trim(),
      bio: bio.trim() === "" ? null : bio.trim(),
      accent_color: accentEnabled ? parseHex(accent) : null,
      theme: cosmeticsOf(draft).theme ?? null,
      avatar_decoration: draft.avatar_decoration,
      profile_effect: draft.profile_effect,
      nameplate: draft.nameplate,
    };
    busy = true;
    error = null;
    notice = null;
    const outcome = await saveGuildProfile(guildId, patch);
    busy = false;
    if (outcome.ok) {
      notice = "Profil de serveur enregistré.";
      pushToast({ title: "Profil de serveur enregistré", body: "", tone: "info", action: null }, 2_500);
    } else {
      error = outcome.error;
    }
  }

  async function saveEntrance(): Promise<void> {
    entranceBusy = true;
    entranceNotice = null;
    entranceFailure = null;
    try {
      const raw = await request<Record<string, unknown>>("PATCH", `/guilds/${idSegment(guildId)}/members/@me`, {
        entrance_sound: entranceOfKey(entrance),
      });
      entrance = entranceKey(readEntrance(raw.entrance_sound));
      entranceBase = entrance;
      entranceNotice = entrance === "none" ? "Ce serveur reprend votre son d'entrée principal." : "Son d'entrée de ce serveur enregistré.";
    } catch {
      entranceFailure = "Le son d'entrée n'a pas pu être enregistré. Réessayez dans un instant.";
    } finally {
      entranceBusy = false;
    }
  }

  function pickAvatar(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file === null || busy) {
      return;
    }
    error = null;
    cropping = file;
  }

  async function applyCrop(result: CropResult): Promise<void> {
    cropping = null;
    busy = true;
    error = null;
    const outcome = await changeGuildAvatar(guildId, result.file, result.fields);
    busy = false;
    if (!outcome.ok) {
      error = outcome.error;
    }
  }

  async function dropAvatar(): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    error = null;
    const outcome = await changeGuildAvatar(guildId, null);
    busy = false;
    if (!outcome.ok) {
      error = outcome.error;
    }
  }
</script>

<form class="guild-profile" onsubmit={save} data-testid="guild-profile">
  <p class="ui-hint">
    Ce profil ne s'affiche que sur ce serveur : liste des membres, messages et carte de profil.
  </p>
  <div class="preview" style:--profile-accent={accentEnabled ? accent : undefined}>
    <span class="avatar" style:background={picture === null && $app.user ? accentColor($app.user.id) : undefined}>
      {#if picture}
        <img src={picture} alt="" />
      {:else}
        {initials(shownName)}
      {/if}
    </span>
    <span class="who">
      <strong>{shownName}</strong>
      <small>@{$app.user?.username ?? ""}</small>
    </span>
  </div>
  <fieldset class="ui-section" disabled={busy || !loaded}>
    <legend>Avatar du serveur</legend>
    <div class="ui-actions">
      <label class="button-primary file">
        <Icon name="upload" size={16} />
        Choisir une image
        <input type="file" accept={IMAGE_TYPES} onchange={pickAvatar} data-testid="guild-avatar-input" />
      </label>
      {#if profile?.avatar_url}
        <button type="button" class="button-quiet" onclick={() => void dropAvatar()}>Retirer</button>
      {/if}
    </div>
    <p class="ui-hint">
      GIF animé accepté. Vous recadrez l'image avant l'envoi : 512 × 512 pour une image fixe, 256 × 256 pour une animation.
    </p>
  </fieldset>
  <fieldset class="ui-section" disabled={busy || !loaded}>
    <legend>Identité</legend>
    <label class="ui-form-label">
      Surnom ({NICK_MAX} caractères au plus)
      <input class="ui-field" type="text" bind:value={nick} maxlength={NICK_MAX} data-testid="guild-nick" />
    </label>
    <label class="ui-form-label">
      Biographie sur ce serveur ({Array.from(bio).length} / {BIO_MAX})
      <textarea use:formatField={{ bio: true }} class="ui-field" bind:value={bio} maxlength={BIO_MAX} rows="3" data-testid="guild-bio"></textarea>
    </label>
    <RcordSwitch label="Couleur d'accentuation du profil" bind:checked={accentEnabled} testid="guild-accent-enabled" />
    {#if accentEnabled}
      <input class="color" type="color" bind:value={accent} aria-label="Couleur d'accentuation" data-testid="guild-accent" />
    {/if}
  </fieldset>
  <fieldset class="ui-section" disabled={busy || !loaded}>
    <legend>Apparence sur ce serveur</legend>
    <p class="ui-hint">Laissez « Comme votre profil principal » pour reprendre le thème et les décorations de votre compte.</p>
    <CosmeticsEditor
      {draft}
      scope="guild"
      name={shownName}
      username={$app.user?.username ?? ""}
      userId={$app.user?.id ?? ""}
      {picture}
      inherited={$app.user?.cosmetics}
      disabled={busy || !loaded}
      onchange={(next) => {
        draft = next;
        notice = null;
      }}
    />
  </fieldset>
  {#if error}
    <p class="ui-alert danger" role="alert">{error}</p>
  {/if}
  {#if notice}
    <p class="ui-alert success" role="status">{notice}</p>
  {/if}
  <div class="ui-actions">
    <button class="button-primary" type="submit" disabled={busy || !loaded} data-testid="guild-profile-save">
      Enregistrer
    </button>
  </div>
</form>

<fieldset class="ui-section" disabled={!loaded || entranceBusy} data-testid="guild-entrance">
  <legend>Son d'entrée sur ce serveur</legend>
  <p class="ui-hint">
    Remplace votre son d'entrée principal dans les salons vocaux de ce serveur. Les membres qui l'ont désactivé ne
    l'entendent pas.
  </p>
  <div class="entrance-list" role="radiogroup" aria-label="Son d'entrée sur ce serveur">
    {#each entranceOptions as option (option.key)}
      <button
        type="button"
        class="entrance-choice"
        role="radio"
        aria-checked={entrance === option.key}
        data-testid={`guild-entrance-${option.key.replace(":", "-")}`}
        onclick={() => {
          entrance = option.key;
          entranceNotice = null;
        }}
      >
        {option.label}
      </button>
    {/each}
  </div>
  <div class="ui-actions">
    <button
      type="button"
      class="button-primary"
      disabled={entrance === entranceBase || entranceBusy}
      data-testid="guild-entrance-save"
      onclick={() => void saveEntrance()}
    >
      {entranceBusy ? "Enregistrement…" : "Enregistrer le son d'entrée"}
    </button>
    {#if entranceNotice}
      <span class="ui-hint" role="status" data-testid="guild-entrance-saved">{entranceNotice}</span>
    {/if}
  </div>
  {#if entranceFailure}
    <p class="ui-alert danger" role="alert">{entranceFailure}</p>
  {/if}
</fieldset>

<PublicName {guildId} quiet={!$app.channels.some((channel) => channel.public_web === true)} />

{#if cropping !== null}
  {@const file = cropping}
  {#await import("./AvatarCropModal.svelte") then loaded}
    <loaded.default
      {file}
      target="avatar"
      decoration={draft.avatar_decoration ?? $app.user?.cosmetics?.avatar_decoration ?? null}
      onconfirm={(result) => void applyCrop(result)}
      oncancel={() => (cropping = null)}
    />
  {:catch}
    <p class="ui-alert danger" role="alert">
      L'éditeur de recadrage n'a pas pu être chargé : vérifiez la connexion au serveur, puis réessayez.
    </p>
  {/await}
{/if}

<style>
  .entrance-list {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .entrance-choice {
    min-height: 32px;
    padding: 4px 12px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: 6px;
    background-color: var(--rcord-bg-secondary);
    color: var(--rcord-text-strong);
    font: inherit;
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .entrance-choice:hover {
    border-color: var(--rcord-border-strong);
  }
  .entrance-choice[aria-checked="true"] {
    border-color: var(--rcord-focus-ring);
    box-shadow: 0 0 0 1px var(--rcord-focus-ring);
  }
  .entrance-choice:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  @media (max-width: 767px) {
    .entrance-choice {
      min-height: 44px;
    }
  }
  .guild-profile {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .preview {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px;
    border-top: 6px solid var(--profile-accent, var(--brand));
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
  }
  .avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 56px;
    height: 56px;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .who strong {
    color: var(--text-strong);
  }
  .who small {
    color: var(--text-faint);
  }
  .file {
    position: relative;
    overflow: hidden;
  }
  .file input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }
  .file:focus-within {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
  .color {
    width: 64px;
    height: 36px;
    padding: 2px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-sm);
    background-color: var(--bg-input);
  }
</style>
