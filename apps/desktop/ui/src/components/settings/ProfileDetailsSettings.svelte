<script lang="ts">
  import { onMount, tick } from "svelte";
  import { request } from "../../lib/api";
  import { motion } from "../../lib/avatarMotion";
  import type { AvatarMotion } from "../../lib/avatarMotion";
  import { openFullProfile } from "../../lib/profileModal";
  import { readCosmetics } from "../../lib/cosmeticIds";
  import { cosmeticsOf, draftOf } from "../../lib/cosmeticDraft";
  import type { CosmeticDraft } from "../../lib/cosmeticDraft";
  import {
    LOCKED_BADGE_KEYS,
    arrangedKeys,
    entranceKey,
    entranceOfKey,
    identityDraftOf,
    identityPatch,
    movedKey,
    readEntrance,
    readLayout,
    toggledHidden,
  } from "../../lib/identityDraft";
  import type { BadgeLayout, IdentityDraft, InstanceDecoration, WearableTag } from "../../lib/identityDraft";
  import { entranceGain } from "../../lib/entranceGate";
  import { BUILTIN_SOUNDS } from "../../lib/soundboard";
  import { BADGE_LABELS, RANKED_LABELS } from "../../lib/profileView";
  import { avatarSource, displayName } from "../../lib/format";
  import { GAMES_MAX, GAME_MAX, PRONOUNS_MAX, cleanGames, readDetails, shownBadges } from "../../lib/profileView";
  import type { ProfileBadge, RankedBadge } from "../../lib/profileView";
  import { app } from "../../lib/store";
  import { chooseAvatarMotion } from "../../lib/accountActions";
  import RcordBadge from "../RcordBadge.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import CosmeticsEditor from "./CosmeticsEditor.svelte";

  const MOTIONS: readonly { id: AvatarMotion; label: string }[] = [
    { id: "hover", label: "Au survol" },
    { id: "always", label: "En continu" },
  ];

  let loaded = $state(false);
  let busy = $state(false);
  let notice = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let pronouns = $state("");
  let draft = $state<CosmeticDraft>(draftOf(null));
  let games = $state<string[]>(Array.from({ length: GAMES_MAX }, () => ""));
  let roleBadges = $state<ProfileBadge[]>([]);
  let rankedBadges = $state<RankedBadge[]>([]);
  let hideActivity = $state(false);
  let hiding = $state(false);
  let hideNotice = $state<string | null>(null);
  let hideFailure = $state<string | null>(null);
  let identity = $state<IdentityDraft>(identityDraftOf(null));
  let identityBase = $state<IdentityDraft>(identityDraftOf(null));
  let wearable = $state<WearableTag[]>([]);
  let instanceDecorations = $state<InstanceDecoration[]>([]);
  let owned = $state<string[]>([]);
  let layout = $state<BadgeLayout>({ order: [], hidden: [] });
  let layoutBusy = $state(false);
  let badgeList = $state<HTMLOListElement | null>(null);
  let layoutNotice = $state<string | null>(null);
  let layoutFailure = $state<string | null>(null);
  let entrance = $state("none");
  let entranceBase = $state("none");
  let entranceBusy = $state(false);
  let entranceNotice = $state<string | null>(null);
  let entranceFailure = $state<string | null>(null);

  const ordered = $derived(arrangedKeys(owned, layout));
  const locked = $derived(roleBadges.filter((badge) => LOCKED_BADGE_KEYS.includes(badge)));

  function badgeLabel(key: string): string {
    return (BADGE_LABELS as Record<string, string>)[key] ?? (RANKED_LABELS as Record<string, string>)[key] ?? key;
  }

  function readList<T>(raw: unknown, pick: (entry: Record<string, unknown>) => T | null): T[] {
    return Array.isArray(raw)
      ? raw.flatMap((item) => {
          const entry = item !== null && typeof item === "object" ? pick(item as Record<string, unknown>) : null;
          return entry === null ? [] : [entry];
        })
      : [];
  }

  function readWearable(raw: unknown): WearableTag[] {
    return readList(raw, (entry) => {
      const tag = entry.tag !== null && typeof entry.tag === "object" ? (entry.tag as Record<string, unknown>) : null;
      return typeof entry.guild_id === "string" &&
        typeof entry.guild_name === "string" &&
        tag !== null &&
        typeof tag.text === "string" &&
        typeof tag.badge === "string" &&
        typeof tag.color === "number"
        ? { guild_id: entry.guild_id, guild_name: entry.guild_name, tag: { text: tag.text, badge: tag.badge, color: tag.color } }
        : null;
    });
  }

  function readDecorations(raw: unknown): InstanceDecoration[] {
    return readList(raw, (entry) =>
      typeof entry.id === "string" &&
      typeof entry.name === "string" &&
      entry.url === `/api/v1/decorations/${entry.id}/image` &&
      entry.still_url === `/api/v1/decorations/${entry.id}/still`
        ? { id: entry.id, name: entry.name, url: entry.url, still_url: entry.still_url, animated: entry.animated === true }
        : null,
    );
  }

  onMount(() => {
    void request<unknown>("GET", "/users/@me/tags")
      .then((raw) => {
        wearable = readWearable(raw);
      })
      .catch(() => undefined);
    void request<unknown>("GET", "/decorations")
      .then((raw) => {
        instanceDecorations = readDecorations(raw);
      })
      .catch(() => undefined);
    void request<unknown>("GET", "/users/@me/profile")
      .then((raw) => {
        const details = readDetails(raw);
        if (details !== null) {
          pronouns = details.pronouns ?? "";
          draft = draftOf(readCosmetics(raw));
          identity = identityDraftOf(readCosmetics(raw));
          identityBase = identity;
          const entry = raw as Record<string, unknown>;
          layout = readLayout(entry.badge_layout);
          owned = [...details.badges, ...details.ranked_badges.map((badge) => badge.kind)];
          entrance = entranceKey(readEntrance(entry.entrance_sound));
          entranceBase = entrance;
          games = Array.from({ length: GAMES_MAX }, (_, index) => details.showcase_games[index] ?? "");
          roleBadges = shownBadges(details.badges, details.ranked_badges);
          rankedBadges = details.ranked_badges;
          hideActivity = details.hide_activity_badges === true;
        }
        loaded = true;
      })
      .catch(() => {
        failure = "Le profil détaillé n'a pas pu être chargé.";
      });
  });

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy) {
      return;
    }
    const chosen = cosmeticsOf(draft);
    busy = true;
    notice = null;
    failure = null;
    try {
      const raw = await request<unknown>("PATCH", "/users/@me/profile", {
        pronouns: pronouns.trim() === "" ? null : pronouns.trim(),
        theme: chosen.theme ?? null,
        avatar_decoration: chosen.avatar_decoration ?? null,
        profile_effect: chosen.profile_effect ?? null,
        nameplate: chosen.nameplate ?? null,
        showcase_games: cleanGames(games),
        ...identityPatch(identityBase, identity),
      });
      identity = identityDraftOf(readCosmetics(raw));
      identityBase = identity;
      notice = "Profil détaillé enregistré";
    } catch {
      failure = "Le profil détaillé n'a pas pu être enregistré : vérifiez les champs, puis réessayez.";
    } finally {
      busy = false;
    }
  }

  async function chooseHidden(next: boolean): Promise<void> {
    hiding = true;
    hideNotice = null;
    hideFailure = null;
    try {
      const raw = await request<unknown>("PATCH", "/users/@me/profile", { hide_activity_badges: next });
      hideActivity = readDetails(raw)?.hide_activity_badges === true;
      hideNotice = hideActivity ? "Badges d'activité masqués aux autres" : "Badges d'activité visibles";
    } catch {
      hideActivity = !next;
      hideFailure = "Le réglage n'a pas pu être enregistré. Réessayez.";
    } finally {
      hiding = false;
    }
  }

  async function saveLayout(): Promise<void> {
    layoutBusy = true;
    layoutNotice = null;
    layoutFailure = null;
    try {
      const raw = await request<unknown>("PATCH", "/users/@me/profile", {
        badge_layout: { order: ordered, hidden: layout.hidden },
      });
      layout = readLayout((raw as Record<string, unknown>).badge_layout);
      layoutNotice = "Ordre et visibilité des badges enregistrés";
    } catch {
      layoutFailure = "L'ordre des badges n'a pas pu être enregistré. Réessayez.";
    } finally {
      layoutBusy = false;
    }
  }

  async function move(key: string, delta: -1 | 1): Promise<void> {
    layout = { ...layout, order: movedKey(ordered, key, delta) };
    layoutNotice = null;
    await tick();
    const same = badgeList?.querySelector<HTMLButtonElement>(`[data-testid="badge-${delta < 0 ? "up" : "down"}-${key}"]`);
    const other = badgeList?.querySelector<HTMLButtonElement>(`[data-testid="badge-${delta < 0 ? "down" : "up"}-${key}"]`);
    (same !== null && same !== undefined && !same.disabled ? same : other)?.focus();
  }

  async function saveEntrance(): Promise<void> {
    entranceBusy = true;
    entranceNotice = null;
    entranceFailure = null;
    try {
      const raw = await request<unknown>("PATCH", "/users/@me/profile", { entrance_sound: entranceOfKey(entrance) });
      entrance = entranceKey(readEntrance((raw as Record<string, unknown>).entrance_sound));
      entranceBase = entrance;
      entranceNotice = entrance === "none" ? "Son d'entrée retiré" : "Son d'entrée enregistré";
    } catch {
      entranceFailure = "Le son d'entrée n'a pas pu être enregistré. Réessayez.";
    } finally {
      entranceBusy = false;
    }
  }

  async function listen(): Promise<void> {
    const choice = entranceOfKey(entrance);
    if (choice === null || !("builtin" in choice)) {
      return;
    }
    const player = await import("../../lib/entrancePlayer").catch(() => null);
    const played =
      player !== null &&
      (await player.playEntrance(
        { builtin: choice.builtin, soundId: null, guildId: null },
        entranceGain(0.5, $app.audio.soundboardVolume),
        $app.audioOutputId,
      ));
    if (!played) {
      entranceFailure = "L'aperçu n'a pas pu être joué sur cet appareil.";
    }
  }

  function preview(): void {
    const id = $app.user?.id;
    if (id !== undefined) {
      openFullProfile(id);
    }
  }
</script>

<form class="details" id="settings-anchor-profile-details" onsubmit={save} data-testid="profile-details-form">
  <fieldset class="ui-section" disabled={busy || !loaded}>
    <legend>Personnalisation &amp; Cosmétiques</legend>
    <label class="ui-form-label">
      Pronoms ({[...pronouns].length}/{PRONOUNS_MAX})
      <input
        class="ui-field"
        type="text"
        maxlength={PRONOUNS_MAX}
        placeholder="iel, elle, il…"
        bind:value={pronouns}
        data-testid="profile-pronouns"
      />
    </label>

    <CosmeticsEditor
      {draft}
      scope="user"
      name={displayName($app.user)}
      username={$app.user?.username ?? ""}
      userId={$app.user?.id ?? ""}
      picture={avatarSource($app.user?.avatar_url)}
      disabled={busy || !loaded}
      onchange={(next) => {
        draft = next;
        notice = null;
      }}
      {identity}
      {wearable}
      {instanceDecorations}
      onidentity={(next) => {
        identity = next;
        notice = null;
      }}
    />

    <div class="block">
      <span class="ui-form-label">Jeux préférés (vitrine du profil, {GAMES_MAX} au plus)</span>
      <div class="games">
        {#each games as _, index (index)}
          <input
            class="ui-field"
            type="text"
            maxlength={GAME_MAX}
            placeholder={`Jeu ${index + 1}`}
            bind:value={games[index]}
            aria-label={`Jeu préféré ${index + 1}`}
            data-testid={`profile-game-${index}`}
          />
        {/each}
      </div>
    </div>

    <div class="ui-actions">
      <button type="submit" class="button-primary" data-testid="profile-details-save">
        {busy ? "Enregistrement…" : "Enregistrer le profil complet"}
      </button>
      <button type="button" class="button-secondary" data-testid="profile-details-preview" onclick={preview}>
        Voir mon profil
      </button>
      {#if notice}
        <span class="ui-hint" role="status" data-testid="profile-details-saved">{notice}</span>
      {/if}
    </div>
    {#if failure}
      <p class="ui-alert danger" role="alert">{failure}</p>
    {/if}
  </fieldset>
</form>

<fieldset class="ui-section" id="settings-anchor-badges" disabled={!loaded} data-testid="profile-badges">
  <legend>Badges</legend>
  {#if roleBadges.length + rankedBadges.length > 0}
    <ul class="medals" aria-label="Vos badges">
      {#each roleBadges as badge (badge)}
        <li><RcordBadge item={badge} size={28} /></li>
      {/each}
      {#each rankedBadges as entry (entry.kind)}
        <li><RcordBadge item={entry} size={28} /></li>
      {/each}
    </ul>
  {:else if loaded}
    <p class="ui-hint" data-testid="profile-badges-empty">Aucun badge pour l'instant : le temps passé en vocal, en diffusion et en mini-jeux en fait gagner.</p>
  {/if}
  {#if ordered.length + locked.length > 0}
    <span class="ui-form-label" id="badge-order-label">Ordre d'affichage et visibilité</span>
    <ol class="badge-order" aria-labelledby="badge-order-label" data-testid="badge-order" bind:this={badgeList}>
      {#each locked as key (key)}
        <li class="badge-row locked">
          <span class="badge-name">{badgeLabel(key)}</span>
          <span class="ui-hint">Toujours affiché en premier</span>
        </li>
      {/each}
      {#each ordered as key, index (key)}
        <li class="badge-row" data-testid={`badge-row-${key}`}>
          <span class="badge-name">{badgeLabel(key)}</span>
          <span class="badge-actions">
            <button
              type="button"
              class="button-quiet ui-compact"
              aria-label={`Monter « ${badgeLabel(key)} »`}
              disabled={index === 0 || layoutBusy}
              data-testid={`badge-up-${key}`}
              onclick={() => void move(key, -1)}
            >
              ↑
            </button>
            <button
              type="button"
              class="button-quiet ui-compact"
              aria-label={`Descendre « ${badgeLabel(key)} »`}
              disabled={index === ordered.length - 1 || layoutBusy}
              data-testid={`badge-down-${key}`}
              onclick={() => void move(key, 1)}
            >
              ↓
            </button>
            <label class="badge-hide">
              <input
                type="checkbox"
                checked={layout.hidden.includes(key)}
                disabled={layoutBusy}
                data-testid={`badge-hide-${key}`}
                onchange={(event) => {
                  layout = { ...layout, hidden: toggledHidden(layout.hidden, key, (event.currentTarget as HTMLInputElement).checked) };
                  layoutNotice = null;
                }}
              />
              Masquer aux autres
            </label>
          </span>
        </li>
      {/each}
    </ol>
    <div class="ui-actions">
      <button
        type="button"
        class="button-secondary"
        disabled={layoutBusy || ordered.length === 0}
        data-testid="badge-layout-save"
        onclick={() => void saveLayout()}
      >
        {layoutBusy ? "Enregistrement…" : "Enregistrer l'ordre des badges"}
      </button>
      {#if layoutNotice}
        <span class="ui-hint" role="status" data-testid="badge-layout-saved">{layoutNotice}</span>
      {/if}
    </div>
    {#if layoutFailure}
      <p class="ui-alert danger" role="alert">{layoutFailure}</p>
    {/if}
    <p class="ui-hint">
      Les badges de sécurité, de modération, de compte officiel et de robot restent toujours visibles et ne peuvent pas être
      déplacés.
    </p>
  {/if}
  <RcordSwitch
    bind:checked={hideActivity}
    label="Masquer mes badges d'activité aux autres"
    hint="Vocal, diffusion, mini-jeux et victoires : vous continuez de les voir, les autres ne voient que l'ancienneté et les rôles. Le temps reste compté par le serveur."
    testid="profile-hide-activity"
    disabled={hiding || !loaded}
    onchange={(next) => void chooseHidden(next)}
  />
  {#if hideNotice}
    <span class="ui-hint" role="status" data-testid="profile-hide-activity-saved">{hideNotice}</span>
  {/if}
  {#if hideFailure}
    <p class="ui-alert danger" role="alert">{hideFailure}</p>
  {/if}
</fieldset>

<fieldset class="ui-section" id="settings-anchor-entrance" disabled={!loaded || entranceBusy} data-testid="profile-entrance">
  <legend>Son d'entrée vocal</legend>
  <p class="ui-hint">
    Il retentit pour les membres déjà présents quand vous rejoignez un salon vocal de serveur, au plus une fois toutes les
    30 secondes. Un son propre à un serveur se choisit dans « Profil par serveur ».
  </p>
  <div class="entrance-list" role="radiogroup" aria-label="Son d'entrée vocal">
    {#each [{ key: "none", label: "Aucun son" }, ...BUILTIN_SOUNDS.map((sound) => ({ key: `builtin:${sound.key}`, label: `${sound.emoji} ${sound.name}` }))] as option (option.key)}
      <button
        type="button"
        class="entrance-choice"
        role="radio"
        aria-checked={entrance === option.key}
        data-testid={`entrance-${option.key.replace(":", "-")}`}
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
      data-testid="entrance-save"
      onclick={() => void saveEntrance()}
    >
      {entranceBusy ? "Enregistrement…" : "Enregistrer le son d'entrée"}
    </button>
    <button
      type="button"
      class="button-secondary"
      disabled={entrance === "none" || !entrance.startsWith("builtin:")}
      data-testid="entrance-listen"
      onclick={() => void listen()}
    >
      Écouter
    </button>
    {#if entranceNotice}
      <span class="ui-hint" role="status" data-testid="entrance-saved">{entranceNotice}</span>
    {/if}
  </div>
  {#if entranceFailure}
    <p class="ui-alert danger" role="alert">{entranceFailure}</p>
  {/if}
</fieldset>

<fieldset class="ui-section" id="settings-anchor-avatar-motion">
  <legend>Animation des avatars et bannières</legend>
  <div class="chips" role="radiogroup" aria-label="Animation des GIF">
    {#each MOTIONS as entry (entry.id)}
      <button
        type="button"
        class="chip"
        role="radio"
        aria-checked={$motion.pref === entry.id}
        data-testid={`avatar-motion-${entry.id}`}
        onclick={() => chooseAvatarMotion(entry.id)}
      >
        {entry.label}
      </button>
    {/each}
  </div>
  <p class="ui-hint">
    {$motion.reduced
      ? "Votre système demande moins d'animations : avatars et bannières animés restent figés."
      : "Les GIF et WebP animés gardent toutes leurs images ; ce réglage suit votre compte sur tous vos appareils."}
  </p>
</fieldset>

<style>
  .badge-order {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .badge-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
    padding: 6px 10px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: 6px;
    background-color: var(--rcord-bg-secondary);
  }
  .badge-row.locked {
    border-style: dashed;
  }
  .badge-name {
    min-width: 0;
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  .badge-actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .badge-hide {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-inline-start: 8px;
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
  }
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
  .medals {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin: 0 0 8px;
    padding: 0;
    list-style: none;
  }
  .details {
    display: contents;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 34px;
    padding: 4px 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-pill, 999px);
    background-color: var(--rcord-bg-secondary);
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  .chip[aria-checked="true"] {
    border-color: var(--rcord-brand);
    box-shadow: 0 0 0 1px var(--rcord-brand);
  }
  .games {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 8px;
  }
</style>
