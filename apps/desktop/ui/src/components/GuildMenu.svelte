<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../lib/api";
  import type { GuildMenuAction } from "../lib/channelFilter";
  import { display } from "../lib/displayPrefs";
  import { guideOpen, memberGuide } from "../lib/guide";
  import type { IconName } from "../lib/icons";
  import { eventsModal, onboardingPanel } from "../lib/panels";
  import Icon from "./Icon.svelte";

  type Props = {
    canManage: boolean;
    canEvents: boolean;
    officialName?: string | null;
    owner: boolean;
    hideMuted: boolean;
    guildId: Id;
    onaction: (action: GuildMenuAction) => void;
  };

  const COPIED_MS = 1600;

  type Entry = { id: GuildMenuAction; label: string; icon: IconName; danger?: boolean };

  let { canManage, canEvents, officialName = null, owner, hideMuted, guildId, onaction }: Props = $props();

  let menu = $state<HTMLDivElement | null>(null);
  let confirmingLeave = $state(false);
  let copied = $state(false);

  const groups = $derived.by((): Entry[][] => {
    const first: Entry[] = [
      { id: "invite", label: "Inviter sur le serveur", icon: "user-plus" },
      { id: "boosts", label: "Soutenir le serveur", icon: "rocket" },
      { id: "settings", label: "Paramètres du serveur", icon: "settings" },
    ];
    if (canManage) {
      first.push(
        { id: "create-channel", label: "Créer un salon", icon: "plus" },
        { id: "create-category", label: "Créer une catégorie", icon: "folder" },
      );
    }
    if (canEvents) {
      first.push({ id: "create-event", label: "Créer un événement", icon: "clock" });
    }
    if (canEvents && officialName !== null) {
      first.push({ id: "official-config", label: `Configurer ${officialName}`, icon: "bot" });
    }
    const last: Entry[] = $display.developer
      ? [{ id: "copy-id", label: copied ? "Identifiant copié" : "Copier l'identifiant du serveur", icon: "copy" }]
      : [];
    if (!owner) {
      last.push({
        id: "leave",
        label: confirmingLeave ? "Confirmer : quitter le serveur" : "Quitter le serveur",
        icon: "logout",
        danger: true,
      });
    }
    return [
      first,
      [
        { id: "notifications", label: "Paramètres de notifications", icon: "bell" },
        { id: "privacy", label: "Paramètres de confidentialité", icon: "shield-check" },
        { id: "channels-roles", label: "Salons et rôles", icon: "users" },
        ...($memberGuide?.enabled === true ? [{ id: "guide", label: "Guide du serveur", icon: "graduation" } as const] : []),
      ],
      [
        { id: "profile", label: "Modifier le profil par serveur", icon: "pencil" },
        { id: "hide-muted", label: "Masquer les salons en sourdine", icon: "bell-off" },
      ],
      last,
    ];
  });

  function items(): HTMLElement[] {
    return [...(menu?.querySelectorAll<HTMLElement>('[role^="menuitem"]') ?? [])];
  }

  function onKey(event: KeyboardEvent): void {
    const listed = items();
    const index = listed.findIndex((entry) => entry === document.activeElement);
    let next: number;
    if (event.key === "ArrowDown") {
      next = (index + 1) % listed.length;
    } else if (event.key === "ArrowUp") {
      next = (index + listed.length - 1) % listed.length;
    } else if (event.key === "Home") {
      next = 0;
    } else if (event.key === "End") {
      next = listed.length - 1;
    } else {
      return;
    }
    event.preventDefault();
    listed[next]?.focus();
  }

  async function copyId(): Promise<void> {
    try {
      await navigator.clipboard.writeText(guildId);
      copied = true;
      setTimeout(() => (copied = false), COPIED_MS);
    } catch {
      copied = false;
    }
  }

  function pick(entry: Entry): void {
    if (entry.id === "leave" && !confirmingLeave) {
      confirmingLeave = true;
      return;
    }
    if (entry.id === "copy-id") {
      void copyId();
      return;
    }
    if (entry.id === "hide-muted") {
      const next = !hideMuted;
      void import("../lib/channelTools").then((tools) => tools.setHideMuted(guildId, next));
      return;
    }
    if (entry.id === "guide") {
      guideOpen.set(true);
    } else if (entry.id === "create-event") {
      eventsModal.set({ guildId, create: true });
    } else if (entry.id === "channels-roles") {
      onboardingPanel.set({ guildId, mode: "browse" });
    }
    onaction(entry.id);
  }

  onMount(() => {
    items()[0]?.focus();
  });
</script>

<div
  class="menu ui-glass"
  role="menu"
  tabindex="-1"
  aria-label="Menu du serveur"
  data-testid="guild-menu"
  bind:this={menu}
  onkeydown={onKey}
>
  {#each groups as group, index (index)}
    {#if index > 0}
      <hr />
    {/if}
    {#each group as entry (entry.id)}
      <button
        type="button"
        class="item"
        class:danger={entry.danger === true}
        role={entry.id === "hide-muted" ? "menuitemcheckbox" : "menuitem"}
        aria-checked={entry.id === "hide-muted" ? hideMuted : undefined}
        data-testid={`guild-menu-${entry.id}`}
        onclick={() => pick(entry)}
      >
        <span class="label">{entry.label}</span>
        {#if entry.id === "hide-muted"}
          <span class="box" class:checked={hideMuted} aria-hidden="true">
            {#if hideMuted}
              <Icon name="check" size={12} />
            {/if}
          </span>
        {:else}
          <Icon name={entry.icon} size={16} />
        {/if}
      </button>
    {/each}
  {/each}
</div>

<style>
  .menu {
    position: absolute;
    top: calc(100% - 4px);
    right: 8px;
    left: 8px;
    z-index: 6;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
  }
  hr {
    width: calc(100% - 12px);
    height: 1px;
    margin: 4px 6px;
    border: 0;
    background-color: var(--border-subtle);
  }
  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 2rem;
    padding: 5px 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-normal);
    font-size: 0.8125rem;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .item:hover,
  .item:focus-visible {
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .item.danger {
    color: var(--text-danger);
  }
  .item.danger:hover,
  .item.danger:focus-visible {
    background-color: var(--bg-danger-soft);
    color: var(--text-danger);
  }
  .label {
    flex: 1;
    min-width: 0;
  }
  .box {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1rem;
    height: 1rem;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-xs);
    box-sizing: border-box;
  }
  .box.checked {
    border-color: var(--accent);
    background-color: var(--accent);
    color: var(--text-on-accent);
  }
  @media (max-width: 767px) {
    .item {
      min-height: 44px;
    }
  }
</style>
