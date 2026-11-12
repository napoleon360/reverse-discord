<script lang="ts">
  import { onMount } from "svelte";
  import { AUDIT_ACTION_TYPES } from "../lib/api";
  import type { AuditActionType, AuditLogEntry, Id } from "../lib/api";
  import { displayName, formatDate } from "../lib/format";
  import { app, auditActors, auditUser, loadAuditLog, loadOlderAudit } from "../lib/store";

  const ACTION_LABELS: Record<AuditActionType, string> = {
    guild_update: "Serveur modifié",
    channel_create: "Salon créé",
    channel_update: "Salon modifié",
    channel_delete: "Salon supprimé",
    overwrite_update: "Permissions d'un salon modifiées",
    overwrite_delete: "Permissions d'un salon réinitialisées",
    role_create: "Rôle créé",
    role_update: "Rôle modifié",
    role_delete: "Rôle supprimé",
    member_kick: "Membre expulsé",
    member_ban_add: "Membre banni",
    member_ban_remove: "Bannissement révoqué",
    member_timeout: "Exclusion temporaire modifiée",
    member_role_update: "Rôles d'un membre modifiés",
    member_voice_moderate: "Modération vocale",
    message_delete: "Message supprimé",
    message_bulk_delete: "Messages supprimés en masse",
  };
  const CHANGE_LIMIT = 8;
  const VALUE_LIMIT = 60;

  const audit = $derived($app.audit);
  const actors = $derived(auditActors($app));
  const actionFilter = $derived(audit?.actionType ?? "");
  const actorFilter = $derived(audit?.actorId ?? "");

  onMount(() => {
    void loadAuditLog(null, null);
  });

  function readAction(value: string): AuditActionType | null {
    return AUDIT_ACTION_TYPES.find((known) => known === value) ?? null;
  }

  function chooseAction(event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value;
    void loadAuditLog(readAction(value), audit?.actorId ?? null);
  }

  function chooseActor(event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value;
    void loadAuditLog(audit?.actionType ?? null, value === "" ? null : value);
  }

  function personName(userId: Id): string {
    return displayName(auditUser($app, userId), userId);
  }

  function targetLabel(entry: AuditLogEntry): string | null {
    const targetId = entry.target_id;
    if (targetId === null) {
      return null;
    }
    const user = auditUser($app, targetId);
    if (user !== null) {
      return displayName(user);
    }
    const channel = $app.channels.find((candidate) => candidate.id === targetId);
    if (channel !== undefined) {
      return `#${channel.name}`;
    }
    const role = $app.roles.find((candidate) => candidate.id === targetId);
    if (role !== undefined) {
      return `@${role.name}`;
    }
    return targetId === entry.guild_id ? "le serveur" : targetId;
  }

  function shorten(raw: string): string {
    return raw.length > VALUE_LIMIT ? `${raw.slice(0, VALUE_LIMIT - 1)}…` : raw;
  }

  function show(key: string, value: unknown): string {
    if (value === null || value === undefined) {
      return "aucun";
    }
    if (typeof value === "number" && /(_until|_at)$/.test(key)) {
      return formatDate(value);
    }
    if (typeof value === "string") {
      return shorten(value);
    }
    if (typeof value === "boolean") {
      return value ? "oui" : "non";
    }
    return shorten(JSON.stringify(value));
  }

  function describeChanges(changes: unknown): string[] {
    if (typeof changes !== "object" || changes === null || Array.isArray(changes)) {
      return [];
    }
    return Object.entries(changes as Record<string, unknown>)
      .slice(0, CHANGE_LIMIT)
      .map(([key, value]) => {
        if (typeof value === "object" && value !== null && ("old" in value || "new" in value)) {
          const pair = value as { old?: unknown; new?: unknown };
          return `${key} : ${show(key, pair.old)} → ${show(key, pair.new)}`;
        }
        return `${key} : ${show(key, value)}`;
      });
  }
</script>

<section class="tab" aria-label="Journal d'audit">
  <div class="filters">
    <label>
      Action
      <select data-testid="audit-filter-action" value={actionFilter} onchange={chooseAction}>
        <option value="">Toutes les actions</option>
        {#each AUDIT_ACTION_TYPES as kind (kind)}
          <option value={kind}>{ACTION_LABELS[kind]}</option>
        {/each}
      </select>
    </label>
    <label>
      Modérateur
      <select data-testid="audit-filter-actor" value={actorFilter} onchange={chooseActor}>
        <option value="">Tous les modérateurs</option>
        {#each actors as actorId (actorId)}
          <option value={actorId}>{personName(actorId)}</option>
        {/each}
      </select>
    </label>
  </div>
  {#if audit?.error}
    <p class="error" role="alert">{audit.error}</p>
  {/if}
  <ol class="rows">
    {#each audit?.entries ?? [] as entry (entry.id)}
      {@const target = targetLabel(entry)}
      {@const changes = describeChanges(entry.changes)}
      <li data-testid="audit-entry" data-action={entry.action_type} data-entry-id={entry.id}>
        <span class="headline">
          <strong>{ACTION_LABELS[entry.action_type]}</strong>
          <time>{formatDate(entry.created_at)}</time>
        </span>
        <span class="detail">
          par {entry.actor_id === null ? "le système" : personName(entry.actor_id)}{target === null
            ? ""
            : ` · cible : ${target}`}
        </span>
        {#if entry.reason}
          <span class="detail reason">Raison : {entry.reason}</span>
        {/if}
        {#if changes.length > 0}
          <ul class="changes">
            {#each changes as change, index (index)}
              <li>{change}</li>
            {/each}
          </ul>
        {/if}
      </li>
    {:else}
      <li class="empty">
        {audit === null || audit.loading ? "Chargement du journal…" : "Aucune entrée pour ces filtres."}
      </li>
    {/each}
  </ol>
  {#if audit !== null && !audit.complete && audit.entries.length > 0}
    <button
      type="button"
      class="older"
      data-testid="audit-older"
      disabled={audit.loading}
      onclick={() => void loadOlderAudit()}
    >
      {audit.loading ? "Chargement…" : "Entrées plus anciennes"}
    </button>
  {/if}
</section>

<style>
  .tab {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  label {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 180px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  select {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-tertiary);
    color: var(--text-strong);
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .rows > li {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 8px;
    border-radius: 6px;
    background: var(--bg-secondary);
    font-size: 0.8125rem;
  }
  .rows > li.empty {
    background: transparent;
    color: var(--text-faint);
  }
  .headline {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  time,
  .detail {
    color: var(--text-faint);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .reason {
    color: var(--text-normal);
  }
  .changes {
    margin: 2px 0 0;
    padding-left: 18px;
    color: var(--text-muted);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .older {
    align-self: flex-start;
    padding: 8px 14px;
    border: 0;
    border-radius: 6px;
    background: var(--button-secondary-bg);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  .older:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .error {
    margin: 0;
    color: var(--text-danger);
    font-size: 0.8125rem;
  }
</style>
