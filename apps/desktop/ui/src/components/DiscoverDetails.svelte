<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { ApiError } from "../lib/api";
  import type { Id } from "../lib/api";
  import type { InstallPreview, InstallableGuild } from "../lib/appTypes";
  import { installApplication, installPreview } from "../lib/botsApi";
  import { appCategoryLabel, bannerTone, categoryLabel, countLabel, onlineLabel } from "../lib/discover";
  import type { DiscoverableApp, DiscoverableGuild } from "../lib/discover";
  import { verifyApplication, verifyGuild } from "../lib/discoverApi";
  import { escapeLayer } from "../lib/escapeStack";
  import { avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { ADD_REACTIONS, ATTACH_FILES, SEND_MESSAGES, VIEW_CHANNEL } from "../lib/permissions";
  import { portal } from "../lib/portal";
  import { app, selectGuild } from "../lib/store";
  import { failureText } from "../lib/sharedActions";
  import Icon from "./Icon.svelte";
  import PersonalInstall from "./PersonalInstall.svelte";
  import RcordSelect from "./RcordSelect.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";

  type Target = { kind: "server"; guild: DiscoverableGuild } | { kind: "app"; app: DiscoverableApp };

  type Props = {
    target: Target;
    joining: boolean;
    onclose: () => void;
    onjoin: (guild: DiscoverableGuild) => void;
    onverifiedguild: (id: Id, verified: boolean) => void;
    onverifiedapp: (id: Id, verified: boolean) => void;
    oninstalled: (id: Id, stillInstallable: boolean) => void;
  };

  const INSTALL_PERMISSIONS = VIEW_CHANNEL | SEND_MESSAGES | ATTACH_FILES | ADD_REACTIONS;

  let { target, joining, onclose, onjoin, onverifiedguild, onverifiedapp, oninstalled }: Props = $props();

  let preview = $state<InstallPreview | null>(null);

  const subject = untrack(() => target);
  const id = subject.kind === "server" ? subject.guild.id : subject.app.id;
  const name = $derived(preview?.name ?? (subject.kind === "server" ? subject.guild.name : subject.app.name));
  const description = subject.kind === "server" ? subject.guild.description : subject.app.description;
  const bannerImage = $derived(
    avatarPicture(subject.kind === "server" ? subject.guild.banner_url : subject.app.banner_url, {
      motion: $motion,
      always: true,
    }),
  );
  const iconImage = $derived(
    avatarPicture(subject.kind === "server" ? subject.guild.icon_url : preview === null ? subject.app.icon_url : preview.icon_url, {
      motion: $motion,
      always: true,
    }),
  );

  let verified = $state(subject.kind === "server" ? subject.guild.verified : subject.app.verified);
  let verifying = $state(false);
  let notice = $state<{ text: string; error: boolean } | null>(null);
  let choices = $state<InstallableGuild[] | null>(null);
  let chosen = $state<Id | "">("");
  let installing = $state(false);
  let installed = $state<{ guildId: Id; guildName: string } | null>(null);
  let sheet = $state<HTMLDivElement | null>(null);

  const admin = $derived($app.isInstanceAdmin);
  const guildEntry = $derived(target.kind === "server" ? target.guild : null);
  const forGuilds = $derived(preview?.integration_types?.includes("guild_install") !== false);
  const free = $derived((choices ?? []).filter((guild) => guild.installed !== true));
  const options = $derived(
    (choices ?? []).map((guild) => ({
      value: guild.id,
      label: guild.name,
      disabled: guild.installed === true,
      hint: guild.installed === true ? "déjà présente" : undefined,
    })),
  );
  const destination = $derived(chosen === "" ? (free[0]?.id ?? "") : chosen);

  onMount(() => void load());

  async function load(): Promise<void> {
    if (subject.kind !== "app") {
      return;
    }
    try {
      const read = await installPreview(subject.app.id);
      preview = read;
      choices = read.guilds ?? [];
      verified = read.verified ?? verified;
    } catch (failure) {
      choices = [];
      notice = { text: failureText(failure), error: true };
    }
  }

  function reread(read: InstallPreview): void {
    if (preview?.personal !== undefined && read.personal === undefined) {
      notice = {
        text: "Cette application ne s'installe plus pour une personne : la personne qui l'a créée vient de retirer ce choix.",
        error: true,
      };
    }
    preview = read;
  }

  async function toggleVerified(next: boolean): Promise<void> {
    verifying = true;
    notice = null;
    try {
      if (subject.kind === "server") {
        verified = (await verifyGuild(id, next)).verified === true;
        onverifiedguild(id, verified);
      } else {
        verified = (await verifyApplication(id, next)).verified;
        onverifiedapp(id, verified);
      }
    } catch (failure) {
      notice = { text: failureText(failure), error: true };
    } finally {
      verifying = false;
    }
  }

  async function install(): Promise<void> {
    if (subject.kind !== "app" || preview === null || destination === "" || installing) {
      return;
    }
    installing = true;
    notice = null;
    try {
      await installApplication(subject.app.id, destination, INSTALL_PERMISSIONS, preview);
      const guildName = choices?.find((guild) => guild.id === destination)?.name ?? "";
      choices = (choices ?? []).map((guild) => (guild.id === destination ? { ...guild, installed: true } : guild));
      installed = { guildId: destination, guildName };
      chosen = "";
      oninstalled(subject.app.id, free.length > 0);
    } catch (failure) {
      if (failure instanceof ApiError && failure.code === 40183) {
        choices = null;
        await load();
        notice ??= { text: "Cette application vient de changer : relisez avant de répondre.", error: true };
      } else {
        notice = { text: failureText(failure), error: true };
      }
    } finally {
      installing = false;
    }
  }

  function openGuild(guildId: Id): void {
    onclose();
    void selectGuild(guildId);
  }
</script>

<div class="details-layer" use:portal data-testid="discover-details" data-kind={subject.kind}>
  <button type="button" class="details-backdrop" aria-label="Fermer" tabindex="-1" onclick={onclose}></button>
  <div
    class="details"
    role="dialog"
    aria-modal="true"
    aria-labelledby="discover-details-title"
    tabindex="-1"
    bind:this={sheet}
    use:focusTrap={{ initial: () => sheet }}
    use:escapeLayer={onclose}
  >
    <div
      class={`banner tone-${bannerTone(id)}`}
      style:background-image={bannerImage === null ? undefined : `url("${bannerImage}")`}
      aria-hidden="true"
    ></div>
    <button type="button" class="close" aria-label="Fermer" title="Fermer" data-testid="discover-details-close" onclick={onclose}>
      <Icon name="close" size={18} />
    </button>
    <span class="emblem" data-initials={initials(name)} aria-hidden="true">
      {#if iconImage}
        <img src={iconImage} alt="" />
      {/if}
    </span>
    <div class="body">
      <h2 id="discover-details-title">
        <span class="title-text">{name}</span>
        {#if verified}
          <span class="verified" title="Vérifié par l'administration de l'instance" data-testid="discover-details-verified">
            <Icon name="verified" size={18} />
            <span class="sr-only">Vérifié</span>
          </span>
        {/if}
      </h2>
      {#if subject.kind === "server"}
        <p class="kicker">{categoryLabel(subject.guild.category)}</p>
      {:else}
        <ul class="tags" aria-label="Catégories">
          <li class="tag primary">{appCategoryLabel(subject.app.category)}</li>
          {#each subject.app.tags as tag (tag)}
            <li class="tag">{tag}</li>
          {/each}
        </ul>
      {/if}
      <p class="description">{description || "Aucune description pour l'instant."}</p>

      {#if guildEntry !== null}
        <p class="stats">
          <span class="stat"><span class="dot online" aria-hidden="true"></span>{onlineLabel(guildEntry.online_count)}</span>
          <span class="stat"><span class="dot" aria-hidden="true"></span>{countLabel(guildEntry.member_count, "membre")}</span>
        </p>
        <div class="actions">
          <button
            type="button"
            class={guildEntry.joined ? "button-secondary" : "button-primary"}
            disabled={joining}
            data-testid="discover-details-join"
            onclick={() => onjoin(guildEntry)}
          >
            {guildEntry.joined ? "Ouvrir le serveur" : joining ? "Connexion…" : guildEntry.applications === true ? "Postuler" : "Rejoindre le serveur"}
          </button>
        </div>
      {:else if subject.kind === "app"}
        <p class="stats">
          <span class="stat"><Icon name="server" size={14} />{countLabel(subject.app.guild_count, "serveur")}</span>
          <span class="stat"><Icon name="hash" size={14} />{countLabel(subject.app.command_count, "commande")}</span>
        </p>
        {#if forGuilds}
        <section class="install" aria-labelledby="discover-install-title">
          <h3 id="discover-install-title">Ajouter à un serveur</h3>
          {#if choices === null}
            <p class="ui-hint" role="status">Recherche des serveurs que vous gérez…</p>
          {:else if choices.length === 0}
            <p class="ui-hint" data-testid="discover-install-none">
              Il faut la permission « Gérer le serveur » sur au moins un serveur pour ajouter une application.
            </p>
          {:else if free.length === 0}
            <p class="ui-hint" data-testid="discover-install-done">
              Cette application est déjà présente sur tous les serveurs que vous gérez.
            </p>
          {:else}
            <div class="install-row">
              <RcordSelect
                testid="discover-install-guild"
                label="Serveur de destination"
                value={destination}
                {options}
                onchange={(value) => (chosen = value)}
              />
              <button
                type="button"
                class="button-primary"
                disabled={installing || destination === ""}
                data-testid="discover-install"
                onclick={() => void install()}
              >
                {installing ? "Ajout…" : "Ajouter"}
              </button>
            </div>
            <p class="ui-hint">
              Le robot reçoit un rôle qui lui permet de voir les salons, d'écrire, de joindre des fichiers et de réagir ;
              ajustez-le ensuite dans les rôles du serveur.
            </p>
          {/if}
          {#if installed !== null}
            {@const done = installed}
            <p class="ui-alert success done" role="status" data-testid="discover-install-success">
              <span>{name} a rejoint {done.guildName || "le serveur"}.</span>
              <button type="button" class="button-secondary ui-compact" onclick={() => openGuild(done.guildId)}>
                Ouvrir le serveur
              </button>
            </p>
          {/if}
        </section>
        {/if}
        {#if preview?.personal !== undefined}
          <PersonalInstall {preview} onread={reread} ongone={onclose} />
        {/if}
      {/if}

      {#if admin}
        <div class="admin" data-testid="discover-admin">
          <RcordSwitch
            checked={verified}
            label="Vérifié par l'administration"
            hint="Affiche le badge de vérification et place en tête de Découvrir."
            testid="discover-verify"
            disabled={verifying}
            onchange={(next) => void toggleVerified(next)}
          />
        </div>
      {/if}

      {#if notice !== null}
        <p class={`ui-alert ${notice.error ? "danger" : "success"}`} role="alert" data-testid="discover-details-error">
          {notice.text}
        </p>
      {/if}
    </div>
  </div>
</div>

<style>
  .details-layer {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-modal) + 60);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  .details-backdrop {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    background-color: var(--rcord-overlay);
    cursor: default;
  }
  .details {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(32rem, 100%);
    max-height: calc(100vh - 32px);
    overflow-y: auto;
    border-radius: var(--rcord-radius-xl);
    background-color: var(--rcord-surface-raised);
    box-shadow: var(--rcord-shadow-lg);
  }
  .details:focus {
    outline: none;
  }
  .banner {
    flex: none;
    height: 9rem;
    background-color: var(--rcord-surface-inset);
    background-position: center;
    background-size: cover;
  }
  .banner.tone-0 {
    background-image: var(--rcord-discover-tone-0);
  }
  .banner.tone-1 {
    background-image: var(--rcord-discover-tone-1);
  }
  .banner.tone-2 {
    background-image: var(--rcord-discover-tone-2);
  }
  .banner.tone-3 {
    background-image: var(--rcord-discover-tone-3);
  }
  .banner.tone-4 {
    background-image: var(--rcord-discover-tone-4);
  }
  .banner.tone-5 {
    background-image: var(--rcord-discover-tone-5);
  }
  .close {
    position: absolute;
    top: 10px;
    right: 10px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background-color: var(--rcord-stage-scrim);
    color: var(--rcord-stage-text);
    cursor: pointer;
  }
  .close:hover {
    background-color: var(--rcord-stage-control-solid);
  }
  .emblem {
    position: absolute;
    top: calc(9rem - 2.25rem);
    left: 18px;
    display: flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    width: 4.5rem;
    height: 4.5rem;
    overflow: hidden;
    border: 5px solid var(--rcord-surface-raised);
    border-radius: 1.25rem;
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-strong);
    font-size: 1.25rem;
    font-weight: 800;
  }
  .emblem:empty::before {
    content: attr(data-initials);
  }
  .emblem img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 2.75rem 20px 20px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: 1.375rem;
    font-weight: 800;
  }
  .title-text {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .verified {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.5rem;
    height: 1.5rem;
    border-radius: 50%;
    background-color: var(--rcord-discover-verified);
    color: var(--rcord-discover-verified-text);
  }
  .kicker {
    margin: 0;
    color: var(--rcord-text-accent);
    font-size: var(--rcord-font-size-sm);
    font-weight: 700;
    letter-spacing: var(--rcord-letter-spacing-caps);
    text-transform: uppercase;
  }
  .description {
    margin: 0;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-base);
    line-height: 1.5;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
  .stats {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
    margin: 0;
  }
  .stat {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-md);
  }
  .dot {
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
    background-color: var(--rcord-discover-offline);
  }
  .dot.online {
    background-color: var(--rcord-discover-online);
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tag {
    padding: 2px 8px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-weight: 600;
  }
  .tag.primary {
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }
  .install {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px;
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-surface-inset);
  }
  .install h3 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
  }
  .install p {
    margin: 0;
  }
  .install-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .install-row :global(.rcord-select) {
    flex: 1;
    min-width: 12rem;
  }
  .done {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .admin {
    padding-top: 10px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  @media (max-width: 767px) {
    .details-layer {
      align-items: flex-end;
      padding: 0;
    }
    .details {
      width: 100%;
      max-height: 92vh;
      border-radius: var(--rcord-radius-xl) var(--rcord-radius-xl) 0 0;
    }
    .close {
      width: 44px;
      height: 44px;
    }
  }
</style>
