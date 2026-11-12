<script lang="ts">
  import { onMount } from "svelte";
  import { REPORT_STATUSES } from "../lib/api";
  import type { Id, Report, ReportStatus } from "../lib/api";
  import { displayName, formatDate } from "../lib/format";
  import { app, findUser, loadGuildReports, setGuildReportStatus } from "../lib/store";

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

  function chooseStatus(event: Event): void {
    const value = (event.currentTarget as HTMLSelectElement).value;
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
    <label>
      Statut
      <select data-testid="report-filter-status" value={statusFilter} onchange={chooseStatus}>
        {#each REPORT_STATUSES as status (status)}
          <option value={status}>{FILTER_LABELS[status]}</option>
        {/each}
        <option value="">Tous</option>
      </select>
    </label>
    <button
      type="button"
      class="secondary"
      disabled={queue?.loading}
      onclick={() => void loadGuildReports(queue?.status ?? "open")}
    >
      Actualiser
    </button>
  </div>
  {#if queue?.error}
    <p class="error" role="alert">{queue.error}</p>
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
          <blockquote>{report.message_content}</blockquote>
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
              class="secondary"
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
              class="secondary"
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
  .tab {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .toolbar {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }
  label {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    color: #b5bac1;
    font-size: 12px;
  }
  select {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: #1e1f22;
    color: #f2f3f5;
  }
  button {
    padding: 6px 12px;
    border: 0;
    border-radius: 6px;
    background: #5865f2;
    color: #fff;
    font-size: 13px;
    cursor: pointer;
  }
  button.secondary {
    background: #4e5058;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .rows li {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    border-radius: 6px;
    background: #2b2d31;
    font-size: 13px;
  }
  .rows li.empty {
    background: transparent;
    color: #949ba4;
  }
  .headline {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .status {
    flex: none;
    padding: 1px 8px;
    border-radius: 8px;
    background: #4e5058;
    font-size: 11px;
  }
  .status.open {
    background: #da373c;
  }
  .status.resolved {
    background: #23a559;
  }
  .detail {
    color: #949ba4;
    font-size: 12px;
  }
  blockquote {
    margin: 0;
    padding: 4px 8px;
    border-left: 3px solid #4e5058;
    color: #b5bac1;
    overflow-wrap: anywhere;
  }
  .reason {
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .error {
    margin: 0;
    color: #f38c8f;
    font-size: 13px;
  }
</style>
