<script lang="ts">
  import type { Id } from "../lib/api";
  import { onboardingPanel } from "../lib/panels";
  import { app } from "../lib/store";
  import FollowChannelModal from "./FollowChannelModal.svelte";
  import RolePreviewBanner from "./RolePreviewBanner.svelte";
  import ScreeningModal from "./ScreeningModal.svelte";

  type Props = {
    screening: boolean;
    followChannelId: Id | null;
    onclosescreening: () => void;
    onclosefollow: () => void;
  };

  let { screening, followChannelId, onclosescreening, onclosefollow }: Props = $props();
</script>

{#if $app.rolePreview !== null}
  <RolePreviewBanner />
{/if}
{#if screening && $app.activeGuildId !== null}
  {#key $app.activeGuildId}
    <ScreeningModal guildId={$app.activeGuildId} onclose={onclosescreening} />
  {/key}
{/if}
{#if $onboardingPanel !== null}
  {@const view = $onboardingPanel}
  {#key `${view.guildId}:${view.mode}`}
    {#await import("./OnboardingFlow.svelte") then loaded}
      <loaded.default guildId={view.guildId} mode={view.mode} onclose={() => onboardingPanel.set(null)} />
    {:catch}
      <span class="sr-only">Accueil indisponible hors ligne.</span>
    {/await}
  {/key}
{/if}
{#if followChannelId !== null}
  {#key followChannelId}
    <FollowChannelModal channelId={followChannelId} onclose={onclosefollow} />
  {/key}
{/if}
