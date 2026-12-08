<script lang="ts">
  import { onMount } from "svelte";
  import { request } from "../../lib/api";
  import { motion } from "../../lib/avatarMotion";
  import type { AvatarMotion } from "../../lib/avatarMotion";
  import { openFullProfile } from "../../lib/profileModal";
  import {
    DECORATIONS,
    GAMES_MAX,
    GAME_MAX,
    PRONOUNS_MAX,
    cleanGames,
    colorValue,
    hexColor,
    readDetails,
    readableText,
    shownBadges,
  } from "../../lib/profileView";
  import type { ProfileBadge, RankedBadge } from "../../lib/profileView";
  import { app, chooseAvatarMotion } from "../../lib/store";
  import RcordBadge from "../RcordBadge.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  const MOTIONS: readonly { id: AvatarMotion; label: string }[] = [
    { id: "hover", label: "Au survol" },
    { id: "always", label: "En continu" },
  ];

  let loaded = $state(false);
  let busy = $state(false);
  let notice = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let pronouns = $state("");
  let themed = $state(false);
  let primary = $state("#5865f2");
  let accent = $state("#eb459e");
  let decoration = $state<string | null>(null);
  let games = $state<string[]>(Array.from({ length: GAMES_MAX }, () => ""));
  let roleBadges = $state<ProfileBadge[]>([]);
  let rankedBadges = $state<RankedBadge[]>([]);
  let hideActivity = $state(false);
  let hiding = $state(false);
  let hideNotice = $state<string | null>(null);
  let hideFailure = $state<string | null>(null);

  onMount(() => {
    void request<unknown>("GET", "/users/@me/profile")
      .then((raw) => {
        const details = readDetails(raw);
        if (details !== null) {
          pronouns = details.pronouns ?? "";
          themed = details.theme !== null;
          if (details.theme !== null) {
            primary = hexColor(details.theme.primary);
            accent = hexColor(details.theme.accent);
          }
          decoration = details.avatar_decoration;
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
    const first = colorValue(primary);
    const second = colorValue(accent);
    busy = true;
    notice = null;
    failure = null;
    try {
      await request<unknown>("PATCH", "/users/@me/profile", {
        pronouns: pronouns.trim() === "" ? null : pronouns.trim(),
        theme: themed && first !== null && second !== null ? { primary: first, accent: second } : null,
        avatar_decoration: decoration,
        showcase_games: cleanGames(games),
      });
      notice = "Profil détaillé enregistré";
    } catch {
      failure = "Le profil détaillé n'a pas pu être enregistré : vérifiez les champs.";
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

  function preview(): void {
    const id = $app.user?.id;
    if (id !== undefined) {
      openFullProfile(id);
    }
  }
</script>

<form class="details" id="settings-anchor-profile-details" onsubmit={save} data-testid="profile-details-form">
  <fieldset class="ui-section" disabled={busy || !loaded}>
    <legend>Profil complet</legend>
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

    <div class="block">
      <RcordSwitch bind:checked={themed} label="Thème de profil bicolore" testid="profile-theme-toggle" />
      {#if themed}
        <div class="colors">
          <label class="color">
            Couleur principale
            <input type="color" bind:value={primary} data-testid="profile-theme-primary" />
          </label>
          <label class="color">
            Couleur d'accentuation
            <input type="color" bind:value={accent} data-testid="profile-theme-accent" />
          </label>
          <span
            class="swatch"
            style:background-image={`linear-gradient(180deg, ${primary}, ${accent})`}
            style:color={readableText(colorValue(primary) ?? 0)}
            data-testid="profile-theme-preview"
          >
            Aperçu
          </span>
        </div>
      {/if}
    </div>

    <div class="block" role="radiogroup" aria-label="Décoration de l'avatar">
      <span class="ui-form-label">Décoration de l'avatar</span>
      <div class="chips">
        <button
          type="button"
          class="chip"
          role="radio"
          aria-checked={decoration === null}
          data-testid="profile-decoration-none"
          onclick={() => (decoration = null)}
        >
          Aucune
        </button>
        {#each DECORATIONS as entry (entry.id)}
          <button
            type="button"
            class="chip ring-{entry.id}"
            role="radio"
            aria-checked={decoration === entry.id}
            data-testid={`profile-decoration-${entry.id}`}
            onclick={() => (decoration = entry.id)}
          >
            <span class="ring" aria-hidden="true"></span>
            {entry.label}
          </button>
        {/each}
      </div>
    </div>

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
        <li><RcordBadge item={badge} size={32} /></li>
      {/each}
      {#each rankedBadges as entry (entry.kind)}
        <li><RcordBadge item={entry} size={32} /></li>
      {/each}
    </ul>
  {:else if loaded}
    <p class="ui-hint" data-testid="profile-badges-empty">Aucun badge pour l'instant : le temps passé en vocal, en diffusion et en mini-jeux en fait gagner.</p>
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
  .medals {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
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
  .colors {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 12px;
  }
  .color {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.8125rem;
  }
  .color input {
    width: 72px;
    height: 36px;
    padding: 2px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background: transparent;
  }
  .swatch {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 140px;
    height: 56px;
    border-radius: var(--rcord-radius-lg);
    font-weight: 700;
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
  .ring {
    width: 16px;
    height: 16px;
    border-radius: 50%;
  }
  .ring-aurora .ring {
    background: conic-gradient(#5eead4, #818cf8, #f0abfc, #5eead4);
  }
  .ring-ember .ring {
    background: conic-gradient(#f97316, #ef4444, #facc15, #f97316);
  }
  .ring-frost .ring {
    background: conic-gradient(#e0f2fe, #7dd3fc, #c4b5fd, #e0f2fe);
  }
  .ring-neon .ring {
    background: conic-gradient(#22d3ee, #a3e635, #f472b6, #22d3ee);
  }
  .ring-sakura .ring {
    background: conic-gradient(#fbcfe8, #f9a8d4, #fde68a, #fbcfe8);
  }
  .ring-gold .ring {
    background: conic-gradient(#fde68a, #b45309, #fcd34d, #fde68a);
  }
  .games {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 8px;
  }
</style>
