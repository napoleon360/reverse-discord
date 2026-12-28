<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../lib/api";
  import { publicName, showPublicName } from "../lib/community";
  import type { PublicName } from "../lib/community";
  import RcordSwitch from "./RcordSwitch.svelte";

  type Props = { guildId: Id; quiet?: boolean };

  let { guildId, quiet = false }: Props = $props();

  let own = $state<PublicName | null>(null);
  let failure = $state<string | null>(null);
  let busy = $state(false);

  async function load(): Promise<void> {
    failure = null;
    const loaded = await publicName(guildId);
    if (loaded.ok) {
      own = loaded.value;
    } else {
      failure = loaded.error;
    }
  }

  onMount(() => void load());

  async function choose(shown: boolean): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    const saved = await showPublicName(guildId, shown);
    busy = false;
    if (saved.ok) {
      own = saved.value;
      failure = null;
    } else {
      await load();
      failure = saved.error;
    }
  }
</script>

{#if own !== null && (!quiet || own.shown)}
  <div class="choice" data-testid="public-name">
    {#if own.sheltered}
      <p class="ui-hint" data-testid="public-name-sheltered">
        Votre compte est protégé : vous paraissez toujours sous le nom « Membre » sur ces pages.
      </p>
    {:else}
      <RcordSwitch
        bind:checked={() => own?.shown === true, (shown) => void choose(shown)}
        label="Montrer mon nom sur les pages publiques de ce serveur"
        hint={own.shown
          ? `Vos messages publics paraissent sous « ${own.name} », les anciens compris.`
          : "Vos messages publics paraissent sous « Membre », sans avatar ni lien entre eux."}
        testid="public-name-shown"
      />
    {/if}
  </div>
{/if}
{#if failure && !quiet}
  <p class="ui-alert danger" role="alert">{failure}</p>
{/if}

<style>
  .choice {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
</style>
