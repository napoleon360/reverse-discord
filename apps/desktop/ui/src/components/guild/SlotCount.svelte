<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../../lib/api";
  import { guildBoosts } from "../../lib/community";
  import type { SlotLimits } from "../../lib/community";
  import { onDispatch } from "../../lib/panels";

  type Props = { guildId: Id; kind: keyof SlotLimits; count: number };

  let { guildId, kind, count }: Props = $props();

  let limit = $state<number | null>(null);
  let growing = $state(false);

  async function load(): Promise<void> {
    const loaded = await guildBoosts(guildId);
    if (loaded.ok) {
      limit = loaded.value.limits[kind];
      growing = loaded.value.tier < loaded.value.tiers.length - 1;
    }
  }

  onMount(() => {
    void load();
    return onDispatch((event, payload) => {
      if (event === "GUILD_BOOSTS_UPDATE" && payload.guild_id === guildId) {
        void load();
      }
    });
  });
</script>

<span data-testid={`slots-${kind}`}
  >{count}{limit === null ? "" : ` sur ${limit}`}.{limit !== null && count >= limit
    ? growing
      ? " Plus de place : un palier de soutien en ouvre d'autres, sans rien supprimer."
      : " Plus de place : supprimez-en un pour en ajouter un autre."
    : ""}</span
>
