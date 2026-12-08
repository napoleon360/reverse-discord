<script lang="ts">
  import { onMount } from "svelte";
  import { request } from "../../lib/api";
  import { motion } from "../../lib/avatarMotion";
  import type { AvatarMotion } from "../../lib/avatarMotion";
  import { openFullProfile } from "../../lib/profileModal";
  import { cosmeticsOf, draftOf, readCosmetics } from "../../lib/cosmeticIds";
  import type { CosmeticDraft } from "../../lib/cosmeticIds";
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

  onMount(() => {
    void request<unknown>("GET", "/users/@me/profile")
      .then((raw) => {
        const details = readDetails(raw);
        if (details !== null) {
          pronouns = details.pronouns ?? "";
          draft = draftOf(readCosmetics(raw));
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
      await request<unknown>("PATCH", "/users/@me/profile", {
        pronouns: pronouns.trim() === "" ? null : pronouns.trim(),
        theme: chosen.theme ?? null,
        avatar_decoration: chosen.avatar_decoration ?? null,
        profile_effect: chosen.profile_effect ?? null,
        nameplate: chosen.nameplate ?? null,
        showcase_games: cleanGames(games),
      });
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
