<script lang="ts">
  import type { Id } from "../../lib/api";
  import { formatBytes, formatDate } from "../../lib/format";
  import {
    CLASS_LABEL,
    REASON_MAX,
    STATUS_LABEL,
    adminMods,
    adminReports,
    approveVersion,
    featureMod,
    marketError,
    rejectVersion,
    resolveReport,
    reviewQueue,
    reviewSource,
    revokeMod,
    textIssue,
  } from "../../lib/mods/marketplace";
  import type { AdminReport, MarketMod, ReportState, ReviewEntry, ReviewSource } from "../../lib/mods/marketplace";
  import { LEVEL_TEXT, permissionInfo } from "../../lib/plugins/permissions";
  import Icon from "../Icon.svelte";

  type Tab = "queue" | "published" | "reports";

  const TABS: ReadonlyArray<{ id: Tab; label: string }> = [
    { id: "queue", label: "File de revue" },
    { id: "published", label: "Mods publiés" },
    { id: "reports", label: "Signalements" },
  ];
  const REPORT_TEXT: Readonly<Record<ReportState, string>> = { open: "Ouvert", resolved: "Traité", dismissed: "Classé sans suite" };

  let opened = $state(false);
  let tab = $state<Tab>("queue");
  let queue = $state<ReviewEntry[] | null>(null);
  let published = $state<MarketMod[] | null>(null);
  let reports = $state<AdminReport[] | null>(null);
  let reportFilter = $state<ReportState | null>("open");
  let loading = $state(false);
  let error = $state<string | null>(null);
  let saved = $state<{ lead: string; name: string; tail: string } | null>(null);
  let source = $state<ReviewSource | null>(null);
  let sourceFor = $state<Id | null>(null);
  let reasons = $state<Record<Id, string>>({});
  let busy = $state<Id | null>(null);
  let revoking = $state<Id | null>(null);

  async function load(next: Tab = tab): Promise<void> {
    tab = next;
    loading = true;
    error = null;
    try {
      if (next === "queue") {
        queue = await reviewQueue();
      } else if (next === "published") {
        published = await adminMods();
      } else {
        reports = await adminReports(reportFilter);
      }
      opened = true;
    } catch (failure) {
      error = marketError(failure, "La modération du Marketplace n'a pas pu être chargée.");
    } finally {
      loading = false;
    }
  }

  function onTabKey(event: KeyboardEvent): void {
    if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") {
      return;
    }
    event.preventDefault();
    const index = TABS.findIndex((entry) => entry.id === tab);
    const next = TABS[(index + (event.key === "ArrowRight" ? 1 : TABS.length - 1)) % TABS.length];
    void load(next.id);
    document.getElementById(`market-admin-tab-${next.id}`)?.focus();
  }

  async function inspect(entry: ReviewEntry): Promise<void> {
    if (sourceFor === entry.version.id) {
      sourceFor = null;
      source = null;
      return;
    }
    busy = entry.version.id;
    error = null;
    try {
      source = await reviewSource(entry.version.id);
      sourceFor = entry.version.id;
    } catch (failure) {
      error = marketError(failure, "Le code de cette version n'a pas pu être chargé.");
    } finally {
      busy = null;
    }
  }

  async function decide(entry: ReviewEntry, approve: boolean): Promise<void> {
    const reason = reasons[entry.version.id] ?? "";
    if (busy !== null || (!approve && reason.trim() === "")) {
      return;
    }
    busy = entry.version.id;
    error = null;
    saved = null;
    try {
      if (approve) {
        await approveVersion(entry.version.id, reason);
      } else {
        await rejectVersion(entry.version.id, reason);
      }
      saved = {
        lead: "« ",
        name: entry.mod.name,
        tail: approve
          ? ` » version ${entry.version.version} approuvée : elle porte le badge Vérifié.`
          : ` » version ${entry.version.version} refusée : l'auteur voit le motif dans « Mes créations ».`,
      };
      queue = (queue ?? []).filter((item) => item.version.id !== entry.version.id);
      if (sourceFor === entry.version.id) {
        sourceFor = null;
        source = null;
      }
    } catch (failure) {
      error = marketError(failure, "La décision n'a pas été enregistrée.");
    } finally {
      busy = null;
    }
  }

  async function revoke(mod: MarketMod): Promise<void> {
    const reason = reasons[mod.id] ?? "";
    if (busy !== null || textIssue(reason, REASON_MAX, true, true) !== null) {
      return;
    }
    busy = mod.id;
    error = null;
    saved = null;
    try {
      await revokeMod(mod.id, reason);
      revoking = null;
      published = (published ?? []).map((item) => (item.id === mod.id ? { ...item, status: "revoked", featured: false } : item));
      reports = (reports ?? []).filter((item) => item.mod.id !== mod.id || reportFilter !== "open");
      saved = { lead: "« ", name: mod.name, tail: " » est révoqué : chaque appareil connecté le désactive et le met en quarantaine." };
    } catch (failure) {
      error = marketError(failure, "La révocation a échoué.");
    } finally {
      busy = null;
    }
  }

  async function feature(mod: MarketMod): Promise<void> {
    if (busy !== null) {
      return;
    }
    busy = mod.id;
    error = null;
    try {
      await featureMod(mod.id, !mod.featured);
      published = (published ?? []).map((item) => (item.id === mod.id ? { ...item, featured: !mod.featured } : item));
    } catch (failure) {
      error = marketError(failure, "La sélection n'a pas pu être modifiée (8 mods au plus).");
    } finally {
      busy = null;
    }
  }

  async function settle(report: AdminReport, status: "resolved" | "dismissed"): Promise<void> {
    if (busy !== null) {
      return;
    }
    busy = report.id;
    error = null;
    try {
      await resolveReport(report.id, status);
      reports = (reports ?? [])
        .map((item) => (item.id === report.id ? { ...item, status } : item))
        .filter((item) => reportFilter === null || item.status === reportFilter);
    } catch (failure) {
      error = marketError(failure, "Le signalement n'a pas pu être clos.");
    } finally {
      busy = null;
    }
  }

  function setFilter(next: ReportState | null): void {
    reportFilter = next;
    void load("reports");
  }

  function reasonOf(id: Id): string {
    return reasons[id] ?? "";
  }

  function setReason(id: Id, value: string): void {
    reasons = { ...reasons, [id]: value.slice(0, REASON_MAX) };
  }
</script>

{#snippet modLine(mod: MarketMod)}
  <span class="grow">
    <bdi class="name">{mod.name}</bdi>
    <span class="ui-hint num">
      {CLASS_LABEL[mod.class]} · <code>{mod.manifest_id}</code> · par <bdi class="mod-text">{mod.author.username}</bdi>
    </span>
  </span>
{/snippet}

<div class="review" data-testid="admin-marketplace">
  <p class="ui-hint">
    Relisez le code des plugins avant de les approuver : tout le contenu s'affiche comme du texte brut, jamais interprété.
    Une révocation retire le mod du catalogue, coupe ses téléchargements et le désactive aussitôt sur chaque appareil connecté,
    puis sur les autres à leur prochaine connexion. Chaque décision est inscrite au journal de sécurité.
  </p>
  {#if !opened}
    <div class="ui-actions">
      <button type="button" class="button-secondary" data-testid="admin-market-open" disabled={loading} onclick={() => void load("queue")}>
        <Icon name="shield" size={14} />
        {loading ? "Chargement…" : "Ouvrir la modération (confirmation d'identité)"}
      </button>
    </div>
    {#if error !== null}
      <p class="ui-alert danger" role="alert" data-testid="admin-market-error">{error}</p>
    {/if}
  {:else}
    <div class="ui-tabs" role="tablist" aria-label="Modération du Marketplace">
      {#each TABS as entry (entry.id)}
        <button
          type="button"
          class="ui-tab"
          role="tab"
          id={`market-admin-tab-${entry.id}`}
          aria-selected={tab === entry.id}
          aria-controls="market-admin-panel"
          tabindex={tab === entry.id ? 0 : -1}
          data-testid={`admin-market-tab-${entry.id}`}
          onclick={() => void load(entry.id)}
          onkeydown={onTabKey}
        >
          {entry.label}
        </button>
      {/each}
    </div>
    {#if saved !== null}
      <p class="ui-alert success" role="status" data-testid="admin-market-saved">
        <span>{saved.lead}<bdi class="mod-text">{saved.name}</bdi>{saved.tail}</span>
      </p>
    {/if}
    {#if error !== null}
      <p class="ui-alert danger" role="alert" data-testid="admin-market-error">{error}</p>
    {/if}
    <div class="panel" id="market-admin-panel" role="tabpanel" aria-labelledby={`market-admin-tab-${tab}`}>
      {#if loading}
        <p class="ui-hint" role="status">Chargement…</p>
      {:else if tab === "queue"}
        {#if queue === null || queue.length === 0}
          <p class="ui-empty" data-testid="admin-market-queue-empty">Aucune version n'attend de revue.</p>
        {:else}
          <ul class="items" data-testid="admin-market-queue">
            {#each queue as entry (entry.version.id)}
              <li class="item" data-testid="admin-market-queue-item">
                <div class="ui-row">
                  {@render modLine(entry.mod)}
                  <span class="ui-badge warning">v{entry.version.version}</span>
                </div>
                <p class="ui-hint num">
                  {formatBytes(entry.version.size)} · envoyée le {formatDate(entry.version.created_at)} · SHA-256
                  <code class="hash">{entry.version.sha256}</code>
                </p>
                {#if entry.mod.summary !== ""}
                  <p class="quoted"><bdi>{entry.mod.summary}</bdi></p>
                {/if}
                {#if entry.version.release_notes !== ""}
                  <p class="quoted"><bdi>{entry.version.release_notes}</bdi></p>
                {/if}
                {#if entry.version.permissions.length > 0}
                  <ul class="perms" aria-label="Permissions demandées">
                    {#each entry.version.permissions as permission (permission)}
                      {@const info = permissionInfo(permission)}
                      <li><strong>{info.title}</strong> <span class="ui-hint">{LEVEL_TEXT[info.level]} · {info.detail}</span></li>
                    {/each}
                  </ul>
                {:else}
                  <p class="ui-hint">Aucune permission demandée.</p>
                {/if}
                <div class="ui-actions">
                  <button
                    type="button"
                    class="button-secondary ui-compact"
                    data-testid="admin-market-inspect"
                    aria-expanded={sourceFor === entry.version.id}
                    disabled={busy !== null}
                    onclick={() => void inspect(entry)}
                  >
                    <Icon name="file" size={14} />
                    {sourceFor === entry.version.id ? "Masquer le contenu" : "Examiner le manifeste et le code"}
                  </button>
                </div>
                {#if sourceFor === entry.version.id && source !== null}
                  <div class="source" data-testid="admin-market-source">
                    <h4>manifest.json</h4>
                    <textarea class="code" readonly rows="8" spellcheck="false" aria-label="Manifeste du mod" value={source.manifest}></textarea>
                    {#each source.files as file (file.path)}
                      <h4><code>{file.path}</code> <span class="ui-hint num">· {file.kind} · {formatBytes(file.size)}</span></h4>
                      {#if file.text !== null}
                        <textarea class="code" readonly rows="12" spellcheck="false" aria-label={`Contenu de ${file.path}`} data-testid="admin-market-file" value={file.text}></textarea>
                      {:else}
                        <p class="ui-hint">Fichier binaire ou trop long : non affiché. SHA-256 <code class="hash">{file.sha256}</code></p>
                      {/if}
                    {/each}
                  </div>
                {/if}
                <label class="ui-form-label">
                  Motif (obligatoire pour refuser, visible par l'auteur)
                  <textarea
                    class="ui-field"
                    rows="2"
                    maxlength={REASON_MAX}
                    value={reasonOf(entry.version.id)}
                    data-testid="admin-market-reason"
                    oninput={(event) => setReason(entry.version.id, (event.currentTarget as HTMLTextAreaElement).value)}
                  ></textarea>
                </label>
                <div class="ui-actions">
                  <button type="button" class="button-primary ui-compact" data-testid="admin-market-approve" disabled={busy !== null} onclick={() => void decide(entry, true)}>
                    <Icon name="verified" size={14} />
                    Approuver (badge Vérifié)
                  </button>
                  <button
                    type="button"
                    class="button-danger ui-compact"
                    data-testid="admin-market-reject"
                    disabled={busy !== null || reasonOf(entry.version.id).trim() === ""}
                    onclick={() => void decide(entry, false)}
                  >
                    Refuser
                  </button>
                </div>
              </li>
            {/each}
          </ul>
        {/if}
      {:else if tab === "published"}
        {#if published === null || published.length === 0}
          <p class="ui-empty">Aucun mod publié.</p>
        {:else}
          <ul class="items" data-testid="admin-market-published">
            {#each published as mod (mod.id)}
              <li class="item" data-testid="admin-market-mod">
                <div class="ui-row">
                  {@render modLine(mod)}
                  <span class={`ui-badge ${mod.status === "revoked" ? "danger" : "success"}`}>{STATUS_LABEL[mod.status]}</span>
                  {#if mod.featured}
                    <span class="ui-badge accent">Sélection</span>
                  {/if}
                  {#if mod.withdrawn === true && mod.status !== "revoked"}
                    <span class="ui-badge warning" data-testid="admin-market-withdrawn">Retiré par son auteur</span>
                  {/if}
                </div>
                {#if mod.status !== "revoked"}
                  <div class="ui-actions">
                    {#if mod.withdrawn !== true}
                      <button type="button" class="button-ghost ui-compact" data-testid="admin-market-feature" disabled={busy !== null} onclick={() => void feature(mod)}>
                        <Icon name="star" size={14} />
                        {mod.featured ? "Retirer de la sélection" : "Mettre en avant"}
                      </button>
                    {/if}
                    {#if revoking !== mod.id}
                      <button type="button" class="button-ghost ui-compact danger" data-testid="admin-market-revoke" disabled={busy !== null} onclick={() => (revoking = mod.id)}>
                        <Icon name="ban" size={14} />
                        Révoquer
                      </button>
                    {/if}
                  </div>
                  {#if revoking === mod.id}
                    <div class="revoke" data-testid="admin-market-revoke-form">
                      <label class="ui-form-label">
                        Motif de la révocation (affiché à chaque utilisateur concerné)
                        <textarea
                          class="ui-field"
                          rows="2"
                          maxlength={REASON_MAX}
                          value={reasonOf(mod.id)}
                          data-testid="admin-market-revoke-reason"
                          oninput={(event) => setReason(mod.id, (event.currentTarget as HTMLTextAreaElement).value)}
                        ></textarea>
                      </label>
                      <div class="ui-actions">
                        <button
                          type="button"
                          class="button-danger ui-compact"
                          data-testid="admin-market-revoke-confirm"
                          disabled={busy !== null || textIssue(reasonOf(mod.id), REASON_MAX, true, true) !== null}
                          onclick={() => void revoke(mod)}
                        >
                          {busy === mod.id ? "Révocation…" : "Confirmer la révocation"}
                        </button>
                        <button type="button" class="button-ghost ui-compact" onclick={() => (revoking = null)}>Annuler</button>
                      </div>
                    </div>
                  {/if}
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      {:else}
        <div class="ui-actions" role="group" aria-label="Filtrer les signalements">
          <button type="button" class="ui-tab" aria-pressed={reportFilter === "open"} onclick={() => setFilter("open")}>Ouverts</button>
          <button type="button" class="ui-tab" aria-pressed={reportFilter === null} onclick={() => setFilter(null)}>Tous</button>
        </div>
        {#if reports === null || reports.length === 0}
          <p class="ui-empty" data-testid="admin-market-reports-empty">Aucun signalement {reportFilter === "open" ? "ouvert" : ""}.</p>
        {:else}
          <ul class="items" data-testid="admin-market-reports">
            {#each reports as report (report.id)}
              <li class="item" data-testid="admin-market-report">
                <div class="ui-row">
                  {@render modLine(report.mod)}
                  <span class={`ui-badge ${report.status === "open" ? "warning" : ""}`}>{REPORT_TEXT[report.status]}</span>
                </div>
                <p class="ui-hint num">
                  Signalé par <bdi class="mod-text">{report.reporter.username}</bdi> le {formatDate(report.created_at)}
                </p>
                <p class="quoted"><bdi>{report.reason}</bdi></p>
                {#if report.status === "open"}
                  <div class="ui-actions">
                    <button type="button" class="button-ghost ui-compact" disabled={busy !== null} onclick={() => void settle(report, "resolved")}>Marquer comme traité</button>
                    <button type="button" class="button-ghost ui-compact" disabled={busy !== null} onclick={() => void settle(report, "dismissed")}>Classer sans suite</button>
                  </div>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .review,
  .panel,
  .source,
  .revoke {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .ui-tabs {
    padding: 0;
    border-bottom: 0;
  }
  .items,
  .perms {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  .ui-row {
    flex-wrap: wrap;
    min-width: 0;
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
    overflow-wrap: anywhere;
  }
  .mod-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-inset);
    overflow-wrap: anywhere;
  }
  .quoted {
    margin: 0;
    padding: 6px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    font-size: var(--rcord-font-size-sm);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .source h4 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    overflow-wrap: anywhere;
  }
  .hash {
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
    overflow-wrap: anywhere;
    user-select: all;
  }
  .code {
    width: 100%;
    padding: 8px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
    box-sizing: border-box;
    resize: vertical;
  }
  .num {
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }
</style>
