<script lang="ts">
  import { onMount } from "svelte";
  import { REPORT_STATUSES } from "../lib/apiAll";
  import type { Id, Report, ReportStatus } from "../lib/apiAll";
  import { displayName, formatDate } from "../lib/format";
  import { app, findUser } from "../lib/store";
  import { loadGuildReports, setGuildReportStatus } from "../lib/moderation";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";
  import SpoilerQuote from "./SpoilerQuote.svelte";

  const STATUS_LABELS: Record<ReportStatus, string> = {
    open: "Ouvert",
    resolved: "Résolu",
    dismissed: "Rejeté",
  };
  const FILTER_LABELS: Record<ReportStatus, string> = {
    open: "Ouverts",
    resolved: "Résolus",
    dismissed: "Rejetés",
  };

  let busyId = $state<Id | null>(null);
  let rowErrors = $state<Record<Id, string>>({});

  const queue = $derived($app.reports);
  const statusFilter = $derived(queue === null ? "open" : (queue.status ?? ""));

  onMount(() => {
    void loadGuildReports("open");
  });

  function chooseStatus(value: string): void {
    void loadGuildReports(REPORT_STATUSES.find((status) => status === value) ?? null);
  }

  function person(userId: Id | null): string {
    return userId === null ? "inconnu" : displayName(findUser($app, userId), userId);
  }

  function channelName(channelId: Id | null): string | null {
    if (channelId === null) {
      return null;
    }
    const channel = $app.channels.find((entry) => entry.id === channelId);
    return channel === undefined ? null : `#${channel.name}`;
  }

  async function update(report: Report, status: ReportStatus): Promise<void> {
    if (busyId !== null) {
      return;
    }
    busyId = report.id;
    const outcome = await setGuildReportStatus(report.id, status);
    busyId = null;
    const next = { ...rowErrors };
    if (outcome.ok) {
      delete next[report.id];
    } else {
      next[report.id] = outcome.error;
    }
    rowErrors = next;
  }
</script>

<section class="tab" aria-label="Signalements du serveur">
  <div class="toolbar">
    <label class="ui-form-label">
      Statut
      <RcordSelect
        testid="report-filter-status"
        value={statusFilter as string}
        options={[
          ...REPORT_STATUSES.map((status) => ({ value: status as string, label: FILTER_LABELS[status] })),
          { value: "", label: "Tous" },
        ]}
        onchange={chooseStatus}
      />
    </label>
    <button
      type="button"
      class="button-quiet"
      disabled={queue?.loading}
      onclick={() => void loadGuildReports(queue?.status ?? "open")}
    >
      Actualiser
    </button>
  </div>
  {#if queue?.error}
    <p class="ui-alert danger" role="alert">{queue.error}</p>
  {/if}
  <ul class="rows">
    {#each queue?.reports ?? [] as report (report.id)}
      {@const where = channelName(report.channel_id)}
      <li data-testid={`report-${report.id}`} data-status={report.status}>
        <span class="headline">
          <strong>
            {report.target_message_id === null ? "Membre signalé" : "Message signalé"} :
            {person(report.target_user_id)}
          </strong>
          <span class="status {report.status}">{STATUS_LABELS[report.status]}</span>
        </span>
        <span class="detail">
          Par {person(report.reporter_id)} le {formatDate(report.created_at)}{where === null
            ? ""
            : ` dans ${where}`}
        </span>
        {#if report.message_content}
          <SpoilerQuote content={report.message_content} veiled={report.message_spoiler === true} testid="report-excerpt" />
        {/if}
        <span class="reason">Raison : {report.reason}</span>
        {#if report.resolved_by !== null && report.status !== "open"}
          <span class="detail">
            Traité par {person(report.resolved_by)}{report.resolved_at === null
              ? ""
              : ` le ${formatDate(report.resolved_at)}`}
          </span>
        {/if}
        {#if rowErrors[report.id]}
          <span class="error" role="alert">{rowErrors[report.id]}</span>
        {/if}
        <span class="actions">
          {#if report.status !== "resolved"}
            <button
              class="button-quiet ui-compact"
              type="button"
              data-testid={`report-resolve-${report.id}`}
              disabled={busyId !== null}
              onclick={() => void update(report, "resolved")}
            >
              Marquer comme résolu
            </button>
          {/if}
          {#if report.status !== "dismissed"}
            <button
              type="button"
              class="button-quiet"
              data-testid={`report-dismiss-${report.id}`}
              disabled={busyId !== null}
              onclick={() => void update(report, "dismissed")}
            >
              Rejeter
            </button>
          {/if}
          {#if report.status !== "open"}
            <button
              type="button"
              class="button-quiet"
              data-testid={`report-reopen-${report.id}`}
              disabled={busyId !== null}
              onclick={() => void update(report, "open")}
            >
              Rouvrir
            </button>
          {/if}
        </span>
      </li>
    {:else}
      <li class="empty">
        {queue === null || queue.loading ? "Chargement des signalements…" : "Aucun signalement."}
      </li>
    {/each}
  </ul>
</section>

<style>
  .toolbar {
    display: flex;
    align-items: flex-end;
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
  .detail {
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .rows :global(blockquote) {
    margin: 0;
    padding: 4px 8px;
    border-left: 3px solid var(--border-strong);
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .reason {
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
  .error {
    color: var(--text-danger);
  }
  .toolbar > label {
    flex: 1 1 180px;
  }
  .status {
    flex: none;
    padding: 1px 9px;
    border-radius: var(--radius-pill);
    background-color: var(--bg-selected);
    color: var(--text-normal);
    font-size: 0.6875rem;
    font-weight: 700;
  }
  .status.open {
    background-color: var(--bg-danger-soft);
    color: var(--text-danger);
  }
  .status.resolved {
    background-color: var(--bg-success-soft);
    color: var(--text-success);
  }
  .rows :global(blockquote) {
    border-left-color: var(--brand);
    border-radius: 2px;
    background-color: var(--surface-raised);
  }
  .rows > li {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 0.8125rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
</style>
