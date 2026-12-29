<script lang="ts">
  import type { InvitePreview } from "../lib/api";
  import { openApplication } from "../lib/applicationScreen";
  import { avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { forgetInvitePreview, loadInvitePreview } from "../lib/inviteActions";
  import { counted } from "../lib/inviteOptions";
  import { redeemInvite } from "../lib/lateActions";
  import { app, selectGuild } from "../lib/store";
  import { streamer } from "../lib/streamerMode";
  import Icon from "./Icon.svelte";

  type Props = { code: string };

  type View =
    | { status: "loading" }
    | { status: "invalid" }
    | { status: "unavailable" }
    | { status: "ready"; preview: InvitePreview };

  let { code }: Props = $props();

  let view = $state<View>({ status: "loading" });
  let busy = $state(false);
  let error = $state<string | null>(null);

  const preview = $derived(view.status === "ready" ? view.preview : null);
  const member = $derived(
    preview !== null && $app.guilds.some((guild) => guild.id === preview.guild_id),
  );
  let hovering = $state(false);
  const icon = $derived(avatarPicture(preview?.guild_icon_url, { motion: $motion, hovering }));

  async function load(target: string): Promise<void> {
    view = { status: "loading" };
    error = null;
    try {
      const loaded = await loadInvitePreview(target);
      if (target === code) {
        view = loaded === null ? { status: "invalid" } : { status: "ready", preview: loaded };
      }
    } catch {
      if (target === code) {
        view = { status: "unavailable" };
      }
    }
  }

  $effect(() => {
    void load(code);
  });

  async function join(): Promise<void> {
    if (busy || preview === null) {
      return;
    }
    if (member) {
      await selectGuild(preview.guild_id);
      return;
    }
    if (preview.applications === true) {
      await openApplication({ kind: "invite", code });
      return;
    }
    busy = true;
    error = null;
    const outcome = await redeemInvite(code);
    busy = false;
    if (outcome.ok || outcome.applying === true) {
      return;
    }
    if (outcome.invalid) {
      forgetInvitePreview(code);
      view = { status: "invalid" };
      return;
    }
    error = outcome.error;
  }
</script>

<div
  class="card"
  role="group"
  aria-label="Invitation à rejoindre un serveur"
  data-testid="invite-card"
  data-code={$streamer.hideInvites ? undefined : code}
  data-state={view.status === "ready" && member ? "joined" : view.status}
  onpointerenter={() => (hovering = true)}
  onpointerleave={() => (hovering = false)}
>
  {#if $streamer.hideInvites}
    <p class="note" data-testid="invite-card-hidden">Invitation masquée pendant le mode streamer.</p>
  {:else if view.status === "loading"}
    <p class="note" role="status">Chargement de l'invitation…</p>
  {:else if view.status === "invalid"}
    <p class="ui-label">Vous avez reçu une invitation, mais…</p>
    <div class="row">
      <span class="badge broken" aria-hidden="true"><Icon name="ban" size={22} /></span>
      <div class="names">
        <strong class="name invalid">Invitation invalide / expirée</strong>
        <span class="note">Demandez un nouveau lien à la personne qui vous a invité.</span>
      </div>
    </div>
  {:else if view.status === "unavailable"}
    <div class="row">
      <p class="note grow">Aperçu de l'invitation indisponible.</p>
      <button type="button" class="button-quiet ui-compact" onclick={() => void load(code)}>Réessayer</button>
    </div>
  {:else}
    <p class="ui-label">
      {member ? "Vous avez rejoint ce serveur" : "Vous avez été invité à rejoindre un serveur"}
    </p>
    <div class="row">
      <span class="badge" class:pictured={icon !== null} aria-hidden="true">
        {#if icon}
          <img src={icon} alt="" loading="lazy" referrerpolicy="no-referrer" />
        {:else}
          {initials(view.preview.guild_name)}
        {/if}
      </span>
      <div class="names">
        <strong class="name" data-testid="invite-card-name">{view.preview.guild_name}</strong>
        <span class="counts" data-testid="invite-card-counts">
          <span class="count"><span class="ui-pip online" aria-hidden="true"></span>{view.preview.online_count} en ligne</span>
          <span class="count"><span class="ui-pip" aria-hidden="true"></span>{counted(view.preview.member_count, "membre")}</span>
        </span>
      </div>
      <button
        type="button"
        class="join"
        class:joined={member}
        data-testid="invite-card-join"
        disabled={busy}
        onclick={() => void join()}
      >
        {member ? "Rejoint" : busy ? "Arrivée…" : view.preview.applications === true ? "Postuler" : "Rejoindre"}
      </button>
    </div>
    {#if error}
      <p class="ui-alert danger" role="alert">{error}</p>
    {/if}
  {/if}
</div>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    box-sizing: border-box;
    width: min(432px, 100%);
    margin-top: 6px;
    padding: 14px 16px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .badge {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    overflow: hidden;
    border-radius: 15px;
    background-color: var(--accent);
    background-image: var(--brand-gradient);
    color: var(--text-on-accent);
    font-size: 1rem;
    font-weight: 700;
  }
  .badge.pictured {
    background-image: none;
  }
  .badge.broken {
    background-color: var(--bg-danger-soft);
    background-image: none;
    color: var(--text-danger);
  }
  .badge img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .names {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    color: var(--text-strong);
    font-size: 1rem;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name.invalid {
    color: var(--text-danger);
  }
  .counts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .count {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .note {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .grow {
    flex: 1;
  }
  .join {
    flex: none;
    min-height: 2.25rem;
    padding: 0.5rem 1rem;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    background-color: var(--success);
    color: var(--text-on-accent);
    font-weight: 600;
    cursor: pointer;
    transition:
      box-shadow var(--transition),
      background-color var(--transition);
  }
  .join:hover:not(:disabled) {
    box-shadow: 0 0 0 3px var(--glow-emerald);
  }
  .join:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .join.joined {
    border-color: var(--border-muted);
    background-color: var(--bg-hover);
    color: var(--text-normal);
  }
  .join.joined:hover:not(:disabled) {
    border-color: var(--border-strong);
    box-shadow: none;
  }
  @media (max-width: 767px) {
    .row {
      flex-wrap: wrap;
    }
    .join {
      width: 100%;
      min-height: 44px;
    }
  }
</style>
