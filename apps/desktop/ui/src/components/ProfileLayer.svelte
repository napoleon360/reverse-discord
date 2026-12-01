<script lang="ts">
  import { accountSwitcher, closeFullProfile, fullProfile } from "../lib/profileModal";
</script>

{#if $fullProfile}
  {#key `${$fullProfile.userId}:${$fullProfile.guildId}`}
    {#await import("./FullProfileModal.svelte") then loaded}
      {#if $fullProfile}
        <loaded.default target={$fullProfile} onclose={closeFullProfile} />
      {/if}
    {:catch}
      <span class="sr-only">Module indisponible hors ligne.</span>
    {/await}
  {/key}
{/if}

{#if $accountSwitcher}
  {#await import("./AccountSwitcherModal.svelte") then loaded}
    <loaded.default onclose={() => accountSwitcher.set(false)} />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}
