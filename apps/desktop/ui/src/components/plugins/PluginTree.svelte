<script lang="ts">
  import { emitAction } from "../../lib/plugins/surfaces";
  import type { ActionSurface } from "../../lib/plugins/surfaces";
  import type { UiNode } from "../../lib/plugins/uiTree";
  import Icon from "../Icon.svelte";
  import PluginTree from "./PluginTree.svelte";

  type Props = { nodes: readonly UiNode[]; pluginId: string; surface: ActionSurface };

  let { nodes, pluginId, surface }: Props = $props();

  let toggled = $state<Record<string, boolean>>({});

  function checkedOf(node: Extract<UiNode, { type: "toggle" }>): boolean {
    return toggled[node.actionId] ?? node.checked;
  }

  function flip(node: Extract<UiNode, { type: "toggle" }>): void {
    const next = !checkedOf(node);
    toggled = { ...toggled, [node.actionId]: next };
    emitAction(pluginId, surface, node.actionId, next);
  }

  function percent(node: Extract<UiNode, { type: "progress" }>): number {
    return Math.round((node.value / node.max) * 100);
  }
</script>

{#each nodes as node, index (index)}
  {#if node.type === "text"}
    <p class={`text tone-${node.tone}`} data-testid="plugin-node-text">{node.text}</p>
  {:else if node.type === "heading"}
    <h3 class="heading">{node.text}</h3>
  {:else if node.type === "badge"}
    <span class={`badge tone-${node.tone}`}>{node.text}</span>
  {:else if node.type === "button"}
    <button
      type="button"
      class={node.primary ? "button-primary ui-compact" : "button-secondary ui-compact"}
      data-testid="plugin-node-button"
      onclick={() => emitAction(pluginId, surface, node.actionId, null)}
    >
      {#if node.icon !== null}<Icon name={node.icon} size={14} />{/if}
      <span>{node.label}</span>
    </button>
  {:else if node.type === "toggle"}
    <button type="button" class="toggle" role="switch" aria-checked={checkedOf(node)} data-testid="plugin-node-toggle" onclick={() => flip(node)}>
      <span class="track" aria-hidden="true"><span class="thumb"></span></span>
      <span>{node.label}</span>
    </button>
  {:else if node.type === "progress"}
    <div class="progress">
      <span class="progress-label">{node.label}</span>
      <div class="bar" role="progressbar" aria-label={node.label} aria-valuemin={0} aria-valuemax={node.max} aria-valuenow={node.value}>
        <span class="fill" style:width={`${percent(node)}%`}></span>
      </div>
    </div>
  {:else if node.type === "list"}
    <ul class="list">
      {#each node.items as item, position (position)}
        <li><PluginTree nodes={[item]} {pluginId} {surface} /></li>
      {/each}
    </ul>
  {:else}
    <hr class="divider" />
  {/if}
{/each}

<style>
  .text {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .heading {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    overflow-wrap: anywhere;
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
  .badge {
    display: inline-flex;
    align-self: flex-start;
    max-width: 100%;
    padding: 1px 8px;
    overflow: hidden;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: 999px;
    background-color: var(--rcord-surface-inset);
    font-size: var(--rcord-font-size-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge.tone-normal {
    color: var(--rcord-text-strong);
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
  }
  button span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .toggle {
    padding: 2px 0;
    border: 0;
    background: transparent;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    cursor: pointer;
  }
  .toggle:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .track {
    position: relative;
    flex: none;
    width: 28px;
    height: 16px;
    border-radius: 999px;
    background-color: var(--rcord-border-strong);
    transition: background-color 120ms cubic-bezier(0.2, 0, 0, 1);
  }
  .thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background-color: var(--rcord-bg-primary);
    transition: transform 120ms cubic-bezier(0.2, 0, 0, 1);
  }
  .toggle[aria-checked="true"] .track {
    background-color: var(--rcord-accent);
  }
  .toggle[aria-checked="true"] .thumb {
    transform: translateX(12px);
  }
  .progress {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .progress-label {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .bar {
    height: 6px;
    overflow: hidden;
    border-radius: 999px;
    background-color: var(--rcord-surface-inset);
  }
  .fill {
    display: block;
    height: 100%;
    background-color: var(--rcord-accent);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding-left: 16px;
  }
  .list li {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .divider {
    width: 100%;
    margin: 2px 0;
    border: 0;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  @media (prefers-reduced-motion: reduce) {
    .track,
    .thumb {
      transition: none;
    }
  }
</style>
