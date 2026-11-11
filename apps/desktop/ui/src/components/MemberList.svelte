<script lang="ts">
  import type { User } from "../lib/api";
  import { app } from "../lib/store";
  import type { PresenceStatus } from "../lib/store";

  const labels: Record<PresenceStatus, string> = {
    online: "en ligne",
    idle: "absent",
    dnd: "ne pas déranger",
    offline: "hors ligne",
  };

  function presence(member: User): PresenceStatus {
    return $app.presences[member.id] ?? "offline";
  }
</script>

<section class="members">
  <h3>Membres — {$app.members.length}</h3>
  <ul>
    {#each $app.members as member (member.id)}
      <li>
        <span class="dot {presence(member)}" title={labels[presence(member)]}></span>
        <span class="name">{member.display_name ?? member.username}</span>
        <span class="visually-hidden">({labels[presence(member)]})</span>
      </li>
    {:else}
      <li class="empty">Aucun membre à afficher</li>
    {/each}
  </ul>
</section>

<style>
  .members {
    padding: 12px;
  }
  h3 {
    margin: 0 0 8px;
    color: #949ba4;
    font-size: 11px;
    text-transform: uppercase;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 0;
    font-size: 14px;
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: #80848e;
  }
  .dot.online {
    background: #23a559;
  }
  .dot.idle {
    background: #f0b232;
  }
  .dot.dnd {
    background: #f23f43;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .empty {
    color: #949ba4;
    font-size: 13px;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
