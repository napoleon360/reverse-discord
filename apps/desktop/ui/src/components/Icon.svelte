<script lang="ts">
  import { ICONS } from "../lib/icons";
  import type { IconName } from "../lib/icons";
  import StartIcon from "./StartIcon.svelte";

  type Props = { name: IconName; size?: number; filled?: boolean; duo?: boolean };

  let { name, size, filled, duo }: Props = $props();
</script>

<StartIcon {name} drawing={ICONS[name]} {size} {filled} {duo} />
