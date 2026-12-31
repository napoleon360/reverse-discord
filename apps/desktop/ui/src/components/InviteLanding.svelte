<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { InvitePreview } from "../lib/api";
  import { openApplication } from "../lib/applicationScreen";
  import { avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { forgetInvitePreview, loadInvitePreview } from "../lib/inviteActions";
  import { counted } from "../lib/inviteOptions";
  import { confirmInvite } from "../lib/lateActions";
  import { STEADY_REASON, whenSteady } from "../lib/steady";
  import { app, closeInviteLanding, inviteLanding, selectGuild } from "../lib/store";
  import { requestInviteLogin } from "../lib/accountActions";
  import Icon from "./Icon.svelte";

  type View =
    | { status: "loading" }
    | { status: "invalid" }
    | { status: "unavailable" }
    | { status: "ready"; preview: InvitePreview };

  let view = $state<View>({ status: "loading" });
  let mainAction = $state<HTMLButtonElement | null>(null);
  let steady = $state(false);

  const code = $derived($inviteLanding?.code ?? null);
  const failure = $derived($inviteLanding?.error ?? null);
  const joining = $derived($inviteLanding !== null && $inviteLanding.stage !== "card");
  const signedIn = $derived($app.user !== null);
  const restoring = $derived($app.user === null && $app.token !== null);
  const preview = $derived(view.status === "ready" ? view.preview : null);
  const member = $derived(
    signedIn && preview !== null && $app.guilds.some((guild) => guild.id === preview.guild_id),
  );
  const icon = $derived(avatarPicture(preview?.guild_icon_url, { motion: $motion, always: true }));
  const banner = $derived(avatarPicture(preview?.guild_banner_url, { motion: $motion, always: true }));

  async function load(target: string): Promise<void> {
    view = { status: "loading" };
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
    if (code === null) {
      return;
    }
    if (failure !== null) {
      forgetInvitePreview(code);
    }
    void load(code);
  });

  $effect(() => {
    steady = false;
    return preview === null || !signedIn || member ? undefined : whenSteady((ready) => (steady = ready));
  });

  async function openJoined(): Promise<void> {
    if (preview !== null) {
      await selectGuild(preview.guild_id);
    }
    closeInviteLanding();
  }

  async function apply(target: string): Promise<void> {
    if (!steady) {
      return;
    }
    closeInviteLanding();
    await openApplication({ kind: "invite", code: target });
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !joining) {
      event.stopPropagation();
      closeInviteLanding();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="landing" class:veil={signedIn} data-testid="invite-landing" data-state={view.status}>
  <div
    class="card ui-glass"
    role="dialog"
    aria-modal="true"
    aria-labelledby="invite-landing-title"
    use:focusTrap={{ initial: () => mainAction }}
  >
    {#if view.status === "loading"}
      <p class="lead" id="invite-landing-title" role="status">Chargement de l'invitation…</p>
    {:else if view.status === "ready"}
      {#if banner}
        <img class="banner" src={banner} alt="" referrerpolicy="no-referrer" />
      {/if}
      <span class="badge" class:pictured={icon !== null} class:raised={banner !== null} aria-hidden="true">
        {#if icon}
          <img src={icon} alt="" referrerpolicy="no-referrer" />
        {:else}
          {initials(view.preview.guild_name)}
        {/if}
      </span>
      <div class="titles" id="invite-landing-title">
        <p class="lead">Vous avez été invité à rejoindre</p>
        <h2 data-testid="invite-landing-name">{view.preview.guild_name}</h2>
        {#if view.preview.inviter_name !== null}
          <p class="ui-hint" data-testid="invite-landing-inviter">Invitation de {view.preview.inviter_name}</p>
        {/if}
      </div>
      <p class="counts" data-testid="invite-landing-counts">
        <span class="count"><span class="ui-pip online" aria-hidden="true"></span>{view.preview.online_count} en ligne</span>
        <span class="count"><span class="ui-pip" aria-hidden="true"></span>{counted(view.preview.member_count, "membre")}</span>
      </p>
      {#if failure}
        <p class="ui-alert danger" role="alert" data-testid="invite-landing-error">{failure}</p>
      {:else if view.preview.paused === true && !member}
        <p class="ui-alert warning" role="status" data-testid="invite-landing-paused">
          Ce serveur a suspendu ses invitations quelques minutes après une vague d'arrivées : réessayez un peu plus tard.
        </p>
      {/if}
      {#if !signedIn}
        <button
          type="button"
          class="accept"
          data-testid="invite-landing-login"
          disabled={restoring}
          bind:this={mainAction}
          onclick={requestInviteLogin}
        >
          {restoring ? "Connexion en cours…" : "Se connecter / Créer un compte pour rejoindre"}
        </button>
      {:else if member}
        <button
          type="button"
          class="accept"
          data-testid="invite-landing-open"
          bind:this={mainAction}
          onclick={() => void openJoined()}
        >
          Vous êtes déjà membre : ouvrir le serveur
        </button>
      {:else if view.preview.applications === true}
        <p class="ui-hint">Ce serveur lit chaque candidature avant de répondre.</p>
        <button
          type="button"
          class="accept"
          data-testid="invite-landing-apply"
          aria-describedby="invite-landing-wait"
          disabled={joining || !steady}
          bind:this={mainAction}
          onclick={() => code !== null && void apply(code)}
        >
          Postuler
        </button>
      {:else}
        <button
          type="button"
          class="accept"
          data-testid="invite-landing-accept"
          aria-describedby="invite-landing-wait"
          disabled={joining || view.preview.paused === true || !steady}
          bind:this={mainAction}
          onclick={() => steady && void confirmInvite()}
        >
          {joining ? "Arrivée sur le serveur…" : "Accepter l'invitation"}
        </button>
      {/if}
      {#if signedIn && !member}
        <span class="sr-only" id="invite-landing-wait">{steady ? "" : STEADY_REASON}</span>
      {/if}
      <button
        type="button"
        class="button-quiet dismiss"
        data-testid="invite-landing-dismiss"
        disabled={joining}
        onclick={closeInviteLanding}
      >
        Non merci
      </button>
    {:else}
      <span class="badge broken" aria-hidden="true"><Icon name="ban" size={30} /></span>
      <div class="titles" id="invite-landing-title">
        <h2 data-testid="invite-landing-invalid">
          {view.status === "invalid" ? "Invitation invalide ou expirée" : "Invitation indisponible"}
        </h2>
        <p class="lead">
          {view.status === "invalid"
            ? "Ce lien n'existe plus, a expiré ou a atteint son nombre maximal d'utilisations. Demandez-en un nouveau à la personne qui vous a invité."
            : "Le serveur n'a pas pu décrire cette invitation : vérifiez la connexion, puis réessayez."}
        </p>
      </div>
      {#if view.status === "unavailable" && code !== null}
        <button type="button" class="accept" onclick={() => void load(code)}>Réessayer</button>
      {/if}
      <button
        type="button"
        class="button-quiet dismiss"
        data-testid="invite-landing-dismiss"
        bind:this={mainAction}
        onclick={closeInviteLanding}
      >
        Continuer vers rcord
      </button>
    {/if}
  </div>
</div>

<style>
  .landing {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-modal) + 15);
    display: flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    padding: 16px;
    overflow-y: auto;
    background-color: var(--surface-rail);
    background-image: radial-gradient(circle at 50% 0, var(--glow-brand), transparent 60%);
  }
  .landing.veil {
    background-color: var(--overlay);
    background-image: none;
  }
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    box-sizing: border-box;
    width: min(440px, 100%);
    padding: 28px 24px 22px;
    overflow: hidden;
    border-radius: var(--radius-xl);
    box-shadow: var(--shadow-lg);
    text-align: center;
  }
  .banner {
    display: block;
    width: calc(100% + 48px);
    height: 120px;
    margin: -28px -24px 0;
    object-fit: cover;
  }
  .badge {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 80px;
    height: 80px;
    overflow: hidden;
    border-radius: 24px;
    background-color: var(--accent);
    background-image: var(--brand-gradient);
    color: var(--text-on-accent);
    font-size: 1.75rem;
    font-weight: 700;
    box-shadow: var(--shadow-md);
  }
  .badge.raised {
    margin-top: -54px;
    border: 4px solid var(--surface-raised);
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
  .titles {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-width: 100%;
  }
  .lead {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.9375rem;
    line-height: 1.45;
  }
  h2 {
    margin: 0;
    overflow-wrap: anywhere;
    color: var(--text-strong);
    font-size: 1.5rem;
    font-weight: 700;
    letter-spacing: -0.01em;
  }
  .counts {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px 16px;
    margin: 0;
    color: var(--text-muted);
    font-size: 0.875rem;
  }
  .count {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .accept {
    width: 100%;
    min-height: 2.75rem;
    padding: 0.625rem 1rem;
    border: 0;
    border-radius: var(--radius-md);
    background-color: var(--accent);
    background-image: var(--accent-gradient);
    color: var(--text-on-accent);
    font-size: 0.9375rem;
    font-weight: 600;
    cursor: pointer;
    transition: box-shadow var(--transition);
  }
  .accept:hover:not(:disabled) {
    box-shadow: 0 0 0 3px var(--glow-brand);
  }
  .accept:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .dismiss {
    width: 100%;
  }
  @media (max-width: 767px) {
    .accept,
    .dismiss {
      min-height: 44px;
    }
  }
</style>
