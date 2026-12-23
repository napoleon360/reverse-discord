<script lang="ts">
  import type { Guild } from "../lib/api";
  import { openContextMenu } from "../lib/contextMenu";
  import { avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { app, guildBadge, scopeMuted, selectGuild } from "../lib/store";
  import Icon from "./StartIcon.svelte";

  type Props = {
    guild: Guild;
    zone: string | null;
    onover: (event: DragEvent) => void;
    onleave: () => void;
    ondrop: (event: DragEvent) => void;
    ondragstart: (event: DragEvent) => void;
    ondragend: () => void;
  };

  let { guild, zone, onover, onleave, ondrop, ondragstart, ondragend }: Props = $props();

  let hovering = $state(false);
  const icon = $derived(avatarPicture(guild.icon_url, { motion: $motion, hovering }));
  const badge = $derived(guildBadge($app, guild.id));
  const muted = $derived(scopeMuted($app, "guild", guild.id));
  const active = $derived($app.mode === "guild" && guild.id === $app.activeGuildId);
</script>

<span
  class="guild-slot"
  class:active
  class:unread={badge.unread}
  data-zone={zone}
  role="listitem"
  ondragover={onover}
  ondragleave={onleave}
  ondrop={ondrop}
>
  <span class="pill" aria-hidden="true"></span>
  <button
    type="button"
    class="guild"
    class:active
    class:pictured={icon !== null}
    title={guild.name}
    aria-label={`${guild.name}${badge.unread ? ", messages non lus" : ""}${badge.mentions > 0 ? `, ${badge.mentions} mention${badge.mentions > 1 ? "s" : ""}` : ""}${muted ? ", en sourdine" : ""}`}
    aria-pressed={active}
    data-testid={`guild-${guild.id}`}
    draggable="true"
    {ondragstart}
    {ondragend}
    onclick={() => void selectGuild(guild.id)}
    onpointerenter={() => (hovering = true)}
    onpointerleave={() => (hovering = false)}
    onfocus={() => (hovering = true)}
    onblur={() => (hovering = false)}
    oncontextmenu={(event) => openContextMenu(event, { kind: "guild", guildId: guild.id })}
  >
    {#if icon}
      <img src={icon} alt="" loading="lazy" referrerpolicy="no-referrer" draggable="false" />
    {:else}
      <span class="initials" aria-hidden="true" data-initials={initials(guild.name)}></span>
    {/if}
  </button>
  {#if badge.mentions > 0}
    <span class="count" aria-hidden="true">{badge.mentions > 99 ? "99+" : badge.mentions}</span>
  {/if}
  {#if muted}
    <span class="muted-flag" aria-hidden="true" title="En sourdine" data-testid="guild-muted">
      <Icon name="bell-off" size={11} />
    </span>
  {/if}
</span>
