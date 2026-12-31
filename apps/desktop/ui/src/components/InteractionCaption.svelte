<script lang="ts">
  import type { Message } from "../lib/api";
  import { displayName } from "../lib/format";
  import { app, findUser, launcherOf, lookupUser } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { message: Pick<Message, "app"> };

  let { message }: Props = $props();

  const interaction = $derived(message.app?.interaction);
  const launcher = $derived(launcherOf(message));
  const invoker = $derived(interaction === undefined ? "" : displayName(findUser($app, interaction.user_id), interaction.user_id));

  $effect(() => {
    if (launcher !== null) {
      lookupUser(launcher);
    }
  });
</script>

{#if interaction !== undefined}
  <p class="caption" data-testid="interaction-caption">
    <Icon name="reply" size={14} />
    {#if launcher !== null}Utilisé par <strong>{invoker}</strong> :{:else}<strong>{invoker}</strong> a utilisé{/if} <code
      >{interaction.context_menu === true ? "" : "/"}{interaction.name}</code
    >
  </p>
{/if}

<style>
  .caption {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 2px 0 4px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .caption code {
    color: var(--text-normal);
    font-family: var(--rcord-font-mono, monospace);
  }
</style>
