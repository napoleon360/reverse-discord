<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import Icon from "./Icon.svelte";
  import { ApiError } from "../lib/api";
  import type { InstallPreview } from "../lib/appTypes";
  import { parseInvitePath } from "../lib/botKit";
  import { installApplication, installPreview } from "../lib/botsApi";
  import { avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { PERMISSION_FLAGS } from "../lib/permissionFlags";
  import { STEADY_REASON, whenSteady } from "../lib/steady";
  import { describe, selectGuild } from "../lib/store";
  import PersonalInstall from "./PersonalInstall.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = { onclose: () => void };

  let { onclose }: Props = $props();

  const target = parseInvitePath(window.location.pathname, window.location.search);

  let preview = $state<InstallPreview | null>(null);
  let failure = $state<string | null>(target === null ? "Ce lien d'installation est invalide." : null);
  let guildId = $state("");
  let busy = $state(false);
  let steady = $state(false);
  let missing = $state(target === null);
  let notice = $state<string | null>(null);
  let done = $state<{ guildId: string; guildName: string; permissions: number } | null>(null);

  const requested = $derived(
    PERMISSION_FLAGS.filter((flag) => target !== null && (target.permissions & flag.bit) !== 0),
  );
  const forGuilds = $derived(preview?.integration_types?.includes("guild_install") !== false);
  const choosesGuild = $derived(forGuilds && (preview?.personal === undefined || preview.guilds.length > 0));
  const choices = $derived(
    (preview?.guilds ?? []).map((guild) => ({
      value: guild.id,
      label: guild.name,
      disabled: guild.installed === true,
      hint: guild.installed === true ? "déjà présent" : undefined,
    })),
  );
  const chosen = $derived(guildId === "" ? (choices.find((choice) => !choice.disabled)?.value ?? "") : guildId);
  const icon = $derived(avatarPicture(preview?.icon_url ?? null, { motion: $motion, always: true }));

  $effect(() => (preview === null ? undefined : whenSteady((ready) => (steady = ready))));

  function reason(error: unknown): string {
    if (error instanceof ApiError) {
      if (error.status === 404) {
        return "Cette application n'existe pas ou n'existe plus.";
      }
      if (error.status === 403) {
        return "Il faut la permission « Gérer le serveur » pour ajouter un robot, et le robot ne doit pas y être banni.";
      }
    }
    return describe(error);
  }

  async function authorize(): Promise<void> {
    if (target === null || preview === null || chosen === "" || !steady || busy) {
      return;
    }
    busy = true;
    notice = null;
    try {
      const installed = await installApplication(target.applicationId, chosen, target.permissions, preview);
      done = {
        guildId: chosen,
        guildName: preview.guilds.find((guild) => guild.id === chosen)?.name ?? "",
        permissions: installed.permissions,
      };
      failure = null;
    } catch (error) {
      if (error instanceof ApiError && error.code === 40183) {
        preview = null;
        await load();
        notice = "Cette application vient de changer : relisez avant de répondre.";
      } else {
        failure = reason(error);
      }
    } finally {
      busy = false;
    }
  }

  function reread(read: InstallPreview): void {
    if (preview?.personal !== undefined && read.personal === undefined) {
      notice = "Cette application ne s'installe plus pour une personne : la personne qui l'a créée vient de retirer ce choix.";
    }
    preview = read;
  }

  function finish(open: boolean): void {
    const destination = done?.guildId ?? null;
    history.replaceState(null, "", "/");
    onclose();
    if (open && destination !== null) {
      void selectGuild(destination);
    }
  }

  async function load(): Promise<void> {
    if (target === null) {
      return;
    }
    failure = null;
    missing = false;
    try {
      preview = await installPreview(target.applicationId);
    } catch (error) {
      missing = error instanceof ApiError && error.status === 404;
      failure = reason(error);
    }
  }

  onMount(() => void load());
</script>

<div class="landing" data-testid="bot-invite" data-rcord-protected="bot-invite">
  <div class="card ui-glass" role="dialog" aria-modal="true" aria-labelledby="bot-invite-title" use:focusTrap>
    {#if preview !== null}
      <span class="avatar" aria-hidden="true">
        {#if icon !== null}
          <img src={icon} alt="" />
        {:else}
          {initials(preview.name)}
        {/if}
      </span>
      <h2 id="bot-invite-title">{preview.name} <span class="ui-badge accent">APP</span></h2>
      {#if preview.verified !== undefined}
        <p class="mark">
          {#if preview.verified}
            <span class="ui-badge success" data-testid="bot-invite-verified"><Icon name="verified" size={12} />Vérifiée par l'administration</span>
          {:else}
            <span class="ui-badge warning" data-testid="bot-invite-unverified">Non vérifiée par l'administration</span>
          {/if}
        </p>
      {/if}
      {#if notice !== null}
        <p class="ui-alert warning" role="status" data-testid="bot-invite-changed">{notice}</p>
      {/if}
      {#if preview.description}
        <p class="description">{preview.description}</p>
      {/if}
      {#if done !== null}
        <p class="success" role="status" data-testid="bot-invite-done">
          {preview.name} a rejoint <strong>{done.guildName}</strong>.
        </p>
        <div class="actions">
          <button type="button" class="button-primary" onclick={() => finish(true)} data-testid="bot-invite-open">Ouvrir le serveur</button>
          <button type="button" class="button-quiet" onclick={() => finish(false)}>Fermer</button>
        </div>
      {:else if choosesGuild}
        <p class="lead">Ajouter ce robot à un serveur que vous gérez :</p>
        {#if choices.length === 0}
          <p class="ui-empty" data-testid="bot-invite-no-guild">Vous ne gérez aucun serveur (permission « Gérer le serveur »).</p>
        {:else}
          <RcordSelect
            value={chosen}
            options={choices}
            label="Serveur"
            testid="bot-invite-guild"
            block
            onchange={(value: string) => (guildId = value)}
          />
        {/if}
        <div class="permissions">
          <p class="lead">Il recevra un rôle à son nom avec ces permissions :</p>
          {#if requested.length === 0}
            <p class="ui-hint">Aucune permission particulière.</p>
          {:else}
            <ul data-testid="bot-invite-permissions">
              {#each requested as flag (flag.key)}
                <li title={flag.hint}><Icon name="check" size={14} />{flag.label}</li>
              {/each}
            </ul>
          {/if}
          <p class="ui-hint">Vous ne pouvez accorder que les permissions que vous possédez vous-même.</p>
          {#if preview.reads_messages !== undefined}
            <p class="ui-hint" data-testid="bot-invite-reading" data-reads={preview.reads_messages}>
              {preview.reads_messages
                ? "Ce robot lit le texte et les fichiers de tous les messages des salons qu'il voit."
                : "Dans un salon, ce robot ne lit que les messages qui le mentionnent. Son auteur peut demander à tout lire plus tard, sans nouvel accord de votre part."}
              Vous choisissez les salons qu'il voit par ses rôles et par les permissions de chaque salon.
            </p>
          {/if}
        </div>
        <div class="actions">
          <button
            type="button"
            class="button-primary"
            aria-describedby="bot-invite-wait"
            disabled={!steady || busy || chosen === ""}
            onclick={() => void authorize()}
            data-testid="bot-invite-authorize"
          >
            Autoriser
          </button>
          <span class="sr-only" id="bot-invite-wait">{steady ? "" : STEADY_REASON}</span>
          <button type="button" class="button-quiet" onclick={() => finish(false)}>Annuler</button>
        </div>
      {/if}
      {#if preview.personal !== undefined}
        <PersonalInstall
          {preview}
          onread={reread}
          ongone={() => {
            preview = null;
            failure = "Cette application n'existe pas ou n'existe plus.";
          }}
        />
      {/if}
      {#if !forGuilds && preview.personal === undefined}
        <p class="ui-empty" data-testid="bot-invite-closed">Cette application ne s'installe pas en ce moment.</p>
      {:else if forGuilds && !choosesGuild}
        <p class="ui-hint" data-testid="bot-invite-no-guild">
          Pour l'ajouter à un serveur, il vous faut la permission « Gérer le serveur ». Vous ne l'avez dans aucun serveur.
        </p>
      {/if}
      {#if !choosesGuild}
        <button type="button" class="button-quiet" onclick={() => finish(false)} data-testid="bot-invite-close">Fermer</button>
      {/if}
    {:else}
      <h2 id="bot-invite-title">Installer une application</h2>
      {#if failure === null}
        <p class="ui-hint" role="status">Chargement de l'application…</p>
      {/if}
    {/if}
    {#if failure !== null}
      <p class="ui-alert danger" role="alert" data-testid="bot-invite-error">{failure}</p>
      {#if preview === null}
        {#if !missing}
          <button type="button" class="button-primary" onclick={() => void load()} data-testid="bot-invite-retry">Réessayer</button>
        {/if}
        <button type="button" class="button-quiet" onclick={() => finish(false)}>Fermer</button>
      {/if}
    {/if}
  </div>
</div>

<style>
  .landing {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-modal) + 16);
    display: flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    padding: 16px;
    overflow-y: auto;
    background-color: var(--overlay);
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    box-sizing: border-box;
    width: min(460px, 100%);
    padding: 28px 24px 22px;
    border-radius: var(--radius-xl);
    box-shadow: var(--shadow-lg);
    text-align: center;
  }
  .avatar {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 72px;
    height: 72px;
    overflow: hidden;
    border-radius: 50%;
    background-color: var(--rcord-accent, var(--accent));
    color: var(--text-on-accent, #fff);
    font-size: 1.5rem;
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    color: var(--text-strong);
    font-size: 1.25rem;
  }
  .description,
  .mark,
  .lead {
    margin: 0;
    color: var(--text-muted);
  }
  .permissions {
    align-self: stretch;
    text-align: left;
  }
  .permissions ul {
    margin: 6px 0;
    padding-left: 4px;
    list-style: none;
  }
  .permissions li {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-normal);
    font-size: 0.875rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }
  .success {
    margin: 0;
    color: var(--text-normal);
  }
</style>
