<script lang="ts">
  import { SCREEN_SELECTOR } from "../../lib/protectedScreen";
  import { dismissReply, emitAction, pluginReplies, sidebarPanels, statusBadges, toolbarButtons } from "../../lib/plugins/surfaces";
  import Icon from "../Icon.svelte";
  import PluginTree from "./PluginTree.svelte";

  type Props = { kind: "toolbar" | "sidebar" | "badge" | "replies"; element: HTMLElement };

  let { kind, element }: Props = $props();

  let conversation = $state("");
  const guarded = $derived(element.closest(SCREEN_SELECTOR) !== null);

  $effect(() => {
    const target = element;
    conversation = target.dataset.conversation ?? "";
    const watcher = new MutationObserver(() => {
      conversation = target.dataset.conversation ?? "";
    });
    watcher.observe(target, { attributes: true, attributeFilter: ["data-conversation"] });
    return () => watcher.disconnect();
  });

  const replies = $derived(guarded || conversation === "" ? [] : $pluginReplies.filter((reply) => reply.conversation === conversation));
</script>

{#if kind === "toolbar"}
  {#each $toolbarButtons as button (button.pluginId)}
    <button
      type="button"
      class="icon-button header-button plugin-tool"
      title={`Plugin ${button.pluginId} : ${button.label}`}
      aria-label={`Plugin ${button.pluginId} : ${button.label}`}
      aria-pressed={button.pressed ? true : undefined}
      data-testid="plugin-toolbar-button"
      data-plugin-id={button.pluginId}
      onclick={() => emitAction(button.pluginId, "toolbar", button.actionId, null)}
    >
      <Icon name={button.icon} size={18} />
      <span class="mark" aria-hidden="true"></span>
    </button>
  {/each}
{:else if kind === "badge"}
  {#each $statusBadges as badge (badge.pluginId)}
    <span class={`plugin-badge tone-${badge.tone}`} title={`Plugin ${badge.pluginId} : ${badge.text}`} data-testid="plugin-status-badge" data-plugin-id={badge.pluginId}>
      {#if badge.icon !== null}<Icon name={badge.icon} size={12} />{/if}
      <span class="sr-only">Plugin {badge.pluginId} : </span>
      <span class="badge-text">{badge.text}</span>
    </span>
  {/each}
{:else if kind === "sidebar"}
  {#each $sidebarPanels as panel (panel.pluginId)}
    <section class="plugin-panel" aria-label={`Panneau du plugin ${panel.pluginId}`} data-testid="plugin-sidebar-panel" data-plugin-id={panel.pluginId}>
      <header class="panel-head">
        <h2 class="panel-title">{panel.title}</h2>
        <span class="by">plugin <bdi class="plugin-text" data-testid="plugin-panel-owner">{panel.pluginName}</bdi></span>
      </header>
      <div class="panel-body">
        <PluginTree nodes={panel.tree} pluginId={panel.pluginId} surface="panel" />
      </div>
    </section>
  {/each}
{:else}
  {#each replies as reply (reply.key)}
    <section class="plugin-reply" aria-label={`Réponse du plugin ${reply.pluginId}`} data-testid="plugin-reply" data-plugin-id={reply.pluginId}>
      <header class="reply-head">
        <Icon name="eye-off" size={12} />
        <span class="who">Visible uniquement par vous · plugin <bdi class="plugin-text" data-testid="plugin-reply-owner">{reply.pluginName}</bdi> · /{reply.command}</span>
        <button type="button" class="button-quiet ui-compact" data-testid="plugin-reply-dismiss" onclick={() => dismissReply(reply.key)}>Ignorer</button>
      </header>
      {#if reply.text !== null}
        <p class="reply-text" data-testid="plugin-reply-text">{reply.text}</p>
      {/if}
      {#if reply.tree !== null}
        <div class="reply-tree">
          <PluginTree nodes={reply.tree} pluginId={reply.pluginId} surface="reply" />
        </div>
      {/if}
    </section>
  {/each}
{/if}

<style>
  .plugin-tool {
    position: relative;
    flex: none;
  }
  @media (max-width: 767px) {
    .plugin-tool {
      width: 44px;
      height: 44px;
    }
  }
  .plugin-tool[aria-pressed="true"] {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .mark {
    position: absolute;
    right: 3px;
    bottom: 3px;
    width: 6px;
    height: 6px;
    border: 1px solid var(--rcord-bg-primary);
    border-radius: 2px;
    background-color: var(--rcord-text-muted);
  }
  .plugin-badge {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
    max-width: 120px;
    padding: 1px 6px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: 999px;
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-xs);
    line-height: 1.4;
  }
  .badge-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tone-muted {
    color: var(--rcord-text-muted);
  }
  .tone-success {
    color: var(--rcord-text-success);
  }
  .tone-warning {
    color: var(--rcord-text-warning);
  }
  .tone-danger {
    color: var(--rcord-text-danger);
  }
  .plugin-panel {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 8px;
    padding: 8px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .panel-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }
  .panel-title {
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .by,
  .who {
    flex: none;
    max-width: 50%;
    overflow: hidden;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .plugin-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-raised);
  }
  .panel-body,
  .reply-tree {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .plugin-reply {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0 0 8px;
    padding: 8px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-left: 3px solid var(--rcord-accent);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .reply-head {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--rcord-text-muted);
  }
  .reply-head .who {
    flex: 1;
    max-width: none;
  }
  .reply-text {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
