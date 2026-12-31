<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { getBaseUrl } from "../lib/api";
  import type { Id } from "../lib/api";
  import { avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { issueInvite, sendInvite } from "../lib/inviteActions";
  import type { IssuedInvite } from "../lib/inviteActions";
  import {
    DEFAULT_INVITE,
    EXPIRY_CHOICES,
    USE_CHOICES,
    filterTargets,
    inviteNotice,
    inviteTargets,
  } from "../lib/inviteOptions";
  import type { InviteSettings, InviteTarget } from "../lib/inviteOptions";
  import { inviteLink } from "../lib/invites";
  import { shownKeys } from "../lib/modKeys";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = { guildId: Id; guildName: string; onclose: () => void };

  type Delivery = "sending" | "sent";

  const COPIED_MS = 1800;

  let { guildId, guildName, onclose }: Props = $props();

  let issued = $state<IssuedInvite | null>(null);
  let issuing = $state(false);
  let failure = $state<string | null>(null);
  let editing = $state(false);
  let draft = $state<InviteSettings>({ ...DEFAULT_INVITE });
  let query = $state("");
  let deliveries = $state<Record<string, Delivery>>({});
  let copied = $state(false);
  let copyRefused = $state(false);
  let searchField = $state<HTMLInputElement | null>(null);
  let linkField = $state<HTMLInputElement | null>(null);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;

  const link = $derived(issued === null ? "" : inviteLink(getBaseUrl(), issued.code));
  const memberIds = $derived(
    new Set($app.activeGuildId === guildId ? $app.members.map((member) => member.id) : []),
  );
  const targets = $derived(
    inviteTargets($app.dms, $app.relationships, $app.user?.id ?? null, memberIds),
  );
  const shown = $derived(filterTargets(targets, query));

  async function issue(settings: InviteSettings, fresh: boolean): Promise<void> {
    if (issuing) {
      return;
    }
    issuing = true;
    failure = null;
    const outcome = await issueInvite(guildId, settings, fresh);
    issuing = false;
    if (outcome.ok) {
      issued = outcome.value;
      deliveries = {};
      copied = false;
      copyRefused = false;
      editing = false;
    } else {
      failure = outcome.error;
    }
  }

  onMount(() => {
    void issue({ ...DEFAULT_INVITE }, false);
    return () => {
      if (copyTimer !== null) {
        clearTimeout(copyTimer);
      }
    };
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key !== "Escape") {
      return;
    }
    event.stopPropagation();
    if (editing) {
      editing = false;
    } else {
      onclose();
    }
  }

  function startEditing(): void {
    draft = issued === null ? { ...DEFAULT_INVITE } : { ...issued.settings };
    editing = true;
  }

  function regenerate(event: SubmitEvent): void {
    event.preventDefault();
    void issue({ ...draft }, true);
  }

  async function copy(): Promise<void> {
    if (link === "") {
      return;
    }
    try {
      await navigator.clipboard.writeText(link);
      copied = true;
      copyRefused = false;
      if (copyTimer !== null) {
        clearTimeout(copyTimer);
      }
      copyTimer = setTimeout(() => (copied = false), COPIED_MS);
    } catch {
      copied = false;
      copyRefused = true;
      linkField?.select();
    }
  }

  async function invite(target: InviteTarget): Promise<void> {
    if (link === "" || deliveries[target.key] !== undefined) {
      return;
    }
    deliveries = { ...deliveries, [target.key]: "sending" };
    failure = null;
    const outcome = await sendInvite(target, link);
    if (outcome.ok) {
      deliveries = { ...deliveries, [target.key]: "sent" };
      return;
    }
    deliveries = Object.fromEntries(
      Object.entries(deliveries).filter(([key]) => key !== target.key),
    );
    failure = `${target.title} : ${outcome.error}`;
  }
  let hoveredTarget = $state<string | null>(null);
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button
    type="button"
    class="ui-backdrop"
    tabindex="-1"
    aria-label="Fermer l'invitation"
    onclick={onclose}
  ></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="invite-modal-title"
    data-testid="invite-modal"
    use:focusTrap={{ initial: () => searchField }}
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="user-plus" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="invite-modal-title">Inviter des amis sur {guildName}</h2>
        <p class="ui-dialog-subtitle">
          {editing ? "Réglages du lien d'invitation" : "Envoyez le lien en message privé, ou copiez-le"}
        </p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>

    {#if editing}
      <form class="ui-dialog-body" onsubmit={regenerate} data-testid="invite-settings">
        <label class="ui-form-label">
          Expire après
          <RcordSelect
            testid="invite-expiry"
            bind:value={draft.ttlSecs}
            options={EXPIRY_CHOICES.map((choice) => ({ value: choice.value, label: choice.label }))}
          />
        </label>
        <label class="ui-form-label">
          Nombre maximum d'utilisations
          <RcordSelect
            testid="invite-max-uses"
            bind:value={draft.maxUses}
            options={USE_CHOICES.map((choice) => ({ value: choice.value, label: choice.label }))}
          />
        </label>
        {#if failure}
          <p class="ui-alert danger" role="alert">{failure}</p>
        {/if}
        <div class="ui-actions">
          <button type="button" class="button-quiet" onclick={() => (editing = false)}>Annuler</button>
          <button type="submit" class="button-primary" disabled={issuing} data-testid="invite-generate">
            {issuing ? "Création…" : "Générer un nouveau lien"}
          </button>
        </div>
      </form>
    {:else}
      <div class="ui-dialog-body">
        <input
          class="ui-field"
          type="search"
          bind:value={query}
          bind:this={searchField}
          placeholder="Rechercher des amis"
          aria-label="Rechercher des amis et des conversations"
          autocomplete="off"
          data-testid="invite-search"
        />
        <ul class="targets" aria-label="Amis et conversations">
          {#each shown as target (target.key)}
            {@const avatar = avatarPicture(target.avatarUrl, { motion: $motion, hovering: hoveredTarget === target.key })}
            {@const delivery = deliveries[target.key]}
            <li
              data-testid="invite-target"
              data-key={target.key}
              onpointerenter={() => (hoveredTarget = target.key)}
              onpointerleave={() => (hoveredTarget = null)}
            >
              <span class="avatar" class:pictured={avatar !== null} aria-hidden="true">
                {#if avatar}
                  <img src={avatar} alt="" loading="lazy" referrerpolicy="no-referrer" />
                {:else if target.group}
                  <Icon name="users" size={16} />
                {:else}
                  {initials(target.title)}
                {/if}
              </span>
              <span class="who">
                <span class="title">{target.title}</span>
                <span class="subtitle">{target.subtitle}</span>
              </span>
              <button
                type="button"
                class="send"
                class:sent={delivery === "sent"}
                disabled={link === "" || delivery !== undefined}
                aria-label={delivery === "sent"
                  ? `Invitation envoyée à ${target.title}`
                  : `Inviter ${target.title}`}
                data-testid="invite-send"
                onclick={() => void invite(target)}
              >
                {delivery === "sent" ? "Envoyé" : delivery === "sending" ? "Envoi…" : "Inviter"}
              </button>
            </li>
          {:else}
            <li class="empty">
              {targets.length === 0
                ? "Aucun ami ni conversation à inviter pour l'instant : partagez le lien ci-dessous."
                : "Aucun ami ne correspond à cette recherche."}
            </li>
          {/each}
        </ul>
        {#if failure}
          <p class="ui-alert danger" role="alert" data-testid="invite-error">{failure}</p>
        {/if}
      </div>
      <footer class="share">
        <p class="ui-label" id="invite-link-label">Ou envoyez un lien d'invitation à un ami</p>
        <div class="link-row">
          <input
            class="ui-field link"
            type="text"
            readonly
            value={issuing && issued === null ? "Création du lien…" : link}
            aria-labelledby="invite-link-label"
            data-testid="invite-link"
            data-rcord-sensitive="invite"
            bind:this={linkField}
            onfocus={(event) => event.currentTarget.select()}
          />
          <button
            type="button"
            class="button-primary copy"
            class:done={copied}
            disabled={link === ""}
            data-testid="invite-copy"
            onclick={() => void copy()}
          >
            {copied ? "Copié" : "Copier"}
          </button>
        </div>
        <p class="ui-hint" role="status">
          {#if copyRefused}
            Copie refusée par le navigateur : le lien est sélectionné, utilisez {shownKeys("Ctrl+C")}.
          {:else if issued !== null}
            {inviteNotice(issued.settings)}
          {/if}
          <button type="button" class="ui-link" data-testid="invite-edit" onclick={startEditing}>
            Modifier le lien d'invitation
          </button>
        </p>
      </footer>
    {/if}
  </div>
</div>

<style>
  .panel {
    width: min(480px, 100%);
  }
  .targets {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: 96px;
    max-height: min(280px, 40vh);
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    border-radius: var(--radius-md);
  }
  li:hover {
    background-color: var(--bg-hover);
  }
  li.empty {
    padding: 16px 8px;
    color: var(--text-faint);
    font-size: 0.8125rem;
  }
  li.empty:hover {
    background-color: transparent;
  }
  .avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    overflow: hidden;
    border-radius: 50%;
    background-color: var(--bg-selected);
    color: var(--text-normal);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .avatar img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .avatar.pictured {
    background-color: transparent;
  }
  .who {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .title,
  .subtitle {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .title {
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 600;
  }
  .subtitle {
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .send {
    flex: none;
    min-width: 5.25rem;
    min-height: 2rem;
    padding: 0.25rem 0.75rem;
    border: 1px solid var(--success);
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-success);
    font-size: 0.8125rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .send:hover:not(:disabled) {
    background-color: var(--success);
    color: var(--text-on-accent);
  }
  .send:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .send.sent {
    border-color: var(--border-muted);
    color: var(--text-muted);
    opacity: 1;
  }
  .share {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 8px;
    padding: 14px 18px 16px;
    border-top: 1px solid var(--border-subtle);
  }
  .link-row {
    display: flex;
    gap: 8px;
  }
  .link {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
    font-size: 0.8125rem;
  }
  .copy {
    flex: none;
    min-width: 5.5rem;
  }
  .copy.done {
    background-color: var(--success);
    background-image: none;
  }
  @media (max-width: 767px) {
    .send,
    .copy {
      min-height: 44px;
    }
    .link-row {
      flex-direction: column;
    }
  }
</style>
