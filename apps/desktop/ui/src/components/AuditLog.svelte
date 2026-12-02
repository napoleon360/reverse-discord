<script lang="ts">
  import { onMount } from "svelte";
  import type { AuditActionType, AuditLogEntry, Id } from "../lib/api";
  import { displayName, formatDate } from "../lib/format";
  import { app } from "../lib/store";
  import { auditActors, auditUser, loadAuditLog, loadOlderAudit } from "../lib/moderation";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  const ACTION_LABELS: Record<AuditActionType, string> = {
    guild_update: "Serveur modifié",
    channel_create: "Salon créé",
    channel_update: "Salon modifié",
    channel_delete: "Salon supprimé",
    overwrite_create: "Permissions d'un salon ajoutées",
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
    sound_create: "Son ajouté au soundboard",
    sound_delete: "Son retiré du soundboard",
    emoji_create: "Emoji ajouté",
    emoji_delete: "Emoji supprimé",
    automod_rule_create: "Règle AutoMod créée",
    automod_rule_update: "Règle AutoMod modifiée",
    automod_rule_delete: "Règle AutoMod supprimée",
    automod_block_message: "Message bloqué par AutoMod",
    member_move: "Membre déplacé en vocal",
    member_server_mute: "Micro coupé par le serveur",
    member_server_deafen: "Casque coupé par le serveur",
    member_disconnect: "Membre déconnecté du vocal",
    forum_tag_create: "Tag de forum créé",
    forum_tag_update: "Tag de forum modifié",
    forum_tag_delete: "Tag de forum supprimé",
    forum_post_update: "Post de forum modéré",
    bot_add: "Robot ajouté",
    webhook_create: "Webhook créé",
    webhook_delete: "Webhook supprimé",
    automation_create: "Automatisation créée",
    automation_update: "Automatisation modifiée",
    automation_delete: "Automatisation supprimée",
    automation_run: "Automatisation exécutée",
    sticker_create: "Autocollant ajouté",
    sticker_update: "Autocollant modifié",
    sticker_delete: "Autocollant supprimé",
    message_reactions_clear: "Réactions retirées d'un message",
    member_nick_update: "Pseudo d'un membre changé",
    automod_raid_lockdown: "Confinement anti-raid déclenché",
    automod_raid_lift: "Confinement anti-raid levé",
    onboarding_update: "Accueil du serveur modifié",
  };
  const AUDIT_ACTION_TYPES = Object.keys(ACTION_LABELS) as AuditActionType[];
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

  function chooseAction(value: string): void {
    void loadAuditLog(readAction(value), audit?.actorId ?? null);
  }

  function chooseActor(value: string): void {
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
    <label class="ui-form-label">
      Action
      <RcordSelect
        testid="audit-filter-action"
        value={String(actionFilter)}
        options={[
          { value: "", label: "Toutes les actions" },
          ...AUDIT_ACTION_TYPES.map((kind) => ({ value: String(kind), label: ACTION_LABELS[kind] })),
        ]}
        onchange={chooseAction}
      />
    </label>
    <label class="ui-form-label">
      Modérateur
      <RcordSelect
        testid="audit-filter-actor"
        value={actorFilter as string}
        options={[
          { value: "", label: "Tous les modérateurs" },
          ...actors.map((actorId) => ({ value: actorId as string, label: personName(actorId) })),
        ]}
        onchange={chooseActor}
      />
    </label>
  </div>
  {#if audit?.error}
    <p class="ui-alert danger" role="alert">{audit.error}</p>
  {/if}
  <ol class="rows">
    {#each audit?.entries ?? [] as entry (entry.id)}
      {@const target = targetLabel(entry)}
      {@const changes = describeChanges(entry.changes)}
      <li data-testid="audit-entry" data-action={entry.action_type} data-entry-id={entry.id}>
        <span class="headline">
          <strong>{ACTION_LABELS[entry.action_type] ?? entry.action_type}</strong>
          <time>{formatDate(entry.created_at)}</time>
        </span>
        <span class="detail">
          par {entry.actor_id !== null
            ? personName(entry.actor_id)
            : entry.action_type === "automod_block_message" ||
                entry.action_type === "automod_raid_lockdown" ||
                entry.reason?.startsWith("AutoMod")
              ? "AutoMod"
              : "le système"}{target === null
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
      class="button-quiet ui-compact older"
      data-testid="audit-older"
      disabled={audit.loading}
      onclick={() => void loadOlderAudit()}
    >
      {audit.loading ? "Chargement…" : "Entrées plus anciennes"}
    </button>
  {/if}
</section>

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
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
  .tab {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .rows {
    gap: 6px;
  }
  .rows > li {
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    transition: border-color var(--transition);
  }
  .rows > li:hover {
    border-color: var(--border-strong);
  }
  .rows > li.empty {
    padding: 20px 12px;
    border-color: transparent;
    background-color: transparent;
    text-align: center;
  }
  .filters > label {
    flex: 1 1 180px;
  }
  .older {
    align-self: flex-start;
  }
  .headline strong {
    color: var(--text-strong);
  }
  .rows > li {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.8125rem;
  }
</style>
