<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { idSegment, request } from "../lib/api";
  import type { Id } from "../lib/api";
  import { appearance } from "../lib/appearance";
  import { motion } from "../lib/avatarMotion";
  import { cssColor, readableNameColor, tagBadgeUrl } from "../lib/cosmeticIds";
  import { needsApplication } from "../lib/admission";
  import { openApplication } from "../lib/applicationScreen";
  import { joinDiscoverable } from "../lib/discoverApi";
  import { avatarPicture, initials } from "../lib/format";
  import { adoptGuild } from "../lib/guildActions";
  import { placePopout } from "../lib/popout";
  import { failureText } from "../lib/sharedActions";
  import { selectGuild } from "../lib/store";
  import type { TagCardTarget } from "../lib/tagCard";
  import Icon from "./Icon.svelte";

  type TagGuild = { id: Id; name: string; icon_url?: string | null; member_count: number; member: boolean; joinable: boolean };
  type Card = { text: string; badge: string; color: number; private: boolean; guild?: TagGuild };

  type Props = { target: TagCardTarget; onclose: () => void };

  let { target, onclose }: Props = $props();

  const uid = $props.id();
  let card = $state<Card | null>(null);
  let failure = $state<string | null>(null);
  let busy = $state(false);
  let panel = $state<HTMLDivElement | null>(null);
  let viewportWidth = $state(typeof window === "undefined" ? 1280 : window.innerWidth);
  let viewportHeight = $state(typeof window === "undefined" ? 720 : window.innerHeight);

  const tag = $derived(target.tag);
  const badge = $derived(tagBadgeUrl(card?.badge ?? tag.badge));
  const tint = $derived(cssColor(readableNameColor(card?.color ?? tag.color, $appearance.theme, 3)));
  const placement = $derived(
    placePopout(target.anchor, { x: target.anchor.left, y: target.anchor.bottom }, { width: 260, height: 200 }, {
      width: viewportWidth,
      height: viewportHeight,
    }),
  );
  const guild = $derived(card?.guild ?? null);
  const icon = $derived(guild === null ? null : avatarPicture(guild.icon_url ?? null, { motion: $motion, hovering: false }));
  const members = $derived(
    guild === null ? "" : `${new Intl.NumberFormat("fr-FR").format(guild.member_count)} membre${guild.member_count > 1 ? "s" : ""}`,
  );

  onMount(() => {
    document.addEventListener("keydown", onKey, true);
    let stale = false;
    request<Card>("GET", `/guilds/${idSegment(tag.guild_id)}/tag-card`)
      .then((loaded) => {
        if (!stale) {
          card = loaded;
        }
      })
      .catch((error: unknown) => {
        if (!stale) {
          failure = failureText(error);
        }
      });
    return () => {
      stale = true;
      document.removeEventListener("keydown", onKey, true);
    };
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onclose();
    }
  }

  async function open(): Promise<void> {
    if (guild === null || busy) {
      return;
    }
    busy = true;
    failure = null;
    try {
      if (guild.joinable) {
        const joined = await joinDiscoverable(guild.id);
        adoptGuild(joined.guild);
      }
      await selectGuild(guild.id);
      onclose();
    } catch (error) {
      if (needsApplication(error)) {
        const guildId = guild.id;
        onclose();
        void openApplication({ kind: "discover", guildId });
        return;
      }
      failure = failureText(error);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window bind:innerWidth={viewportWidth} bind:innerHeight={viewportHeight} />

<button type="button" class="backdrop" aria-label="Fermer la carte du tag" tabindex="-1" onclick={onclose}></button>

<div
  class="tag-card"
  role="dialog"
  aria-modal="true"
  aria-labelledby={`${uid}-title`}
  tabindex="-1"
  data-testid="tag-card"
  bind:this={panel}
  use:focusTrap={{ initial: () => panel }}
  style:left={`${placement.left}px`}
  style:top={`${placement.top}px`}
  style:--tag-tint={tint}
>
  <header>
    {#if badge !== null}
      <span class="badge" aria-hidden="true" style:--tag-mask={`url("${badge}")`}></span>
    {/if}
    <h2 id={`${uid}-title`}>Tag {tag.text}</h2>
    <button type="button" class="close" aria-label="Fermer" onclick={onclose}><Icon name="close" size={14} /></button>
  </header>
  {#if failure !== null}
    <p class="error" role="alert">{failure}</p>
  {:else if card === null}
    <p class="muted" aria-busy="true">Chargement du serveur…</p>
  {:else if card.private || guild === null}
    <p class="private" data-testid="tag-card-private"><Icon name="lock" size={14} /><span>Serveur privé</span></p>
  {:else}
    <div class="guild" data-testid="tag-card-guild">
      <span class="icon" aria-hidden="true">
        {#if icon !== null}
          <img src={icon} alt="" />
        {:else}
          {initials(guild.name)}
        {/if}
      </span>
      <span class="identity">
        <strong>{guild.name}</strong>
        <span class="muted">{members}</span>
      </span>
    </div>
    <button type="button" class="button-primary ui-compact" disabled={busy} onclick={open} data-testid="tag-card-open">
      {guild.member ? "Ouvrir le serveur" : "Rejoindre le serveur"}
    </button>
  {/if}
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-modal) + 10);
    border: 0;
    background: transparent;
    cursor: default;
  }
  .tag-card {
    position: fixed;
    z-index: calc(var(--z-modal) + 11);
    display: flex;
    flex-direction: column;
    gap: 12px;
    box-sizing: border-box;
    width: min(260px, calc(100vw - 32px));
    padding: 12px;
    border: 1px solid var(--rcord-border-strong);
    border-radius: 8px;
    background-color: var(--rcord-bg-floating);
    color: var(--rcord-text-strong);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.28);
  }
  .tag-card:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  h2 {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    font-size: 0.9375rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    flex: none;
    width: 20px;
    height: 20px;
    background-color: var(--tag-tint);
    mask: var(--tag-mask) center / contain no-repeat;
  }
  .close {
    display: inline-grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .close:hover {
    background-color: var(--rcord-bg-hover);
    color: var(--rcord-text-strong);
  }
  .close:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
  }
  .guild {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 40px;
    height: 40px;
    overflow: hidden;
    border-radius: 12px;
    background-color: var(--rcord-bg-selected);
    font-weight: 700;
  }
  .icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .identity {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .identity strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .muted {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }
  .private {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
  }
  .error {
    margin: 0;
    color: var(--rcord-text-danger);
    font-size: 0.8125rem;
  }
</style>
