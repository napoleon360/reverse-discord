<script lang="ts">
  import { formatField } from "../../lib/formatAction";
  import { onMount } from "svelte";
  import { ApiError, listAdminUsers } from "../../lib/apiAll";
  import type { AdminUser } from "../../lib/apiAll";
  import { displayName, formatDate } from "../../lib/format";
  import { PLAIN_CONTEXT } from "../../lib/markdown";
  import { listAnnouncements, publishAnnouncement } from "../../lib/systemApi";
  import type { AnnouncementSeverity, SystemAnnouncement } from "../../lib/systemApi";
  import EmbedMarkdown from "../EmbedMarkdown.svelte";
  import RichMessage from "../RichMessage.svelte";

  const TITLE_MAX = 120;
  const BODY_MAX = 4000;
  const EPOCH_MS = 1_767_225_600_000n;
  const SEVERITIES: ReadonlyArray<{ value: AnnouncementSeverity; label: string; hint: string }> = [
    { value: "info", label: "Information", hint: "Respecte le choix des utilisateurs qui ne veulent pas d'annonces générales." },
    { value: "maintenance", label: "Maintenance", hint: "Respecte le choix des utilisateurs qui ne veulent pas d'annonces générales." },
    { value: "security", label: "Sécurité", hint: "Toujours délivrée, même aux utilisateurs qui ont coupé les annonces générales." },
  ];

  let title = $state("");
  let body = $state("");
  let severity = $state<AnnouncementSeverity>("info");
  let audience = $state<"everyone" | "one">("everyone");
  let lookup = $state("");
  let matches = $state<AdminUser[]>([]);
  let target = $state<AdminUser | null>(null);
  let history = $state<SystemAnnouncement[]>([]);
  let busy = $state(false);
  let notice = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;

  const titleLength = $derived(Array.from(title.trim()).length);
  const bodyLength = $derived(Array.from(body.trim()).length);
  const label = $derived(SEVERITIES.find((entry) => entry.value === severity)?.label ?? "Information");
  const preview = $derived(`**[${label}] ${title.trim() || "Titre de l'annonce"}**\n\n${body.trim() || "Le texte Markdown de l'annonce apparaît ici."}`);
  const markup = $derived(/<[a-z/!?]/i.test(title + body));
  const scripted = $derived(/(javascript|vbscript)\s*[:&]|data:text\/html/i.test((title + body).replace(/\s+/g, "")));
  const ready = $derived(
    !busy &&
      titleLength > 0 &&
      titleLength <= TITLE_MAX &&
      bodyLength > 0 &&
      bodyLength <= BODY_MAX &&
      !markup &&
      !scripted &&
      (audience === "everyone" || target !== null),
  );
  const previewId = String((BigInt(Date.now()) - EPOCH_MS) << 22n);

  async function refresh(): Promise<void> {
    try {
      history = await listAnnouncements();
    } catch {
      history = [];
    }
  }

  function search(): void {
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
    }
    target = null;
    const query = lookup.trim();
    if (query === "") {
      matches = [];
      return;
    }
    searchTimer = setTimeout(() => {
      void listAdminUsers({ query, limit: 8 })
        .then((found) => {
          matches = found.filter((entry) => !entry.deleted);
        })
        .catch(() => {
          matches = [];
        });
    }, 250);
  }

  function choose(entry: AdminUser): void {
    target = entry;
    lookup = displayName(entry.user);
    matches = [];
  }

  function explain(error: unknown): string {
    if (error instanceof ApiError) {
      if (error.status === 429) {
        return "Une seule annonce générale par minute : patientez avant de publier la suivante.";
      }
      if (error.status === 404) {
        return "Ce compte n'existe plus ou ne peut pas recevoir d'annonce.";
      }
      return error.message;
    }
    return "La publication a échoué.";
  }

  async function publish(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!ready) {
      return;
    }
    busy = true;
    notice = null;
    failure = null;
    try {
      const sent = await publishAnnouncement({
        title: title.trim(),
        body: body.trim(),
        severity,
        ...(audience === "one" && target !== null ? { target_user_id: target.user.id } : {}),
      });
      notice = `Annonce publiée : ${sent.recipient_count} destinataire${sent.recipient_count > 1 ? "s" : ""}.`;
      title = "";
      body = "";
      await refresh();
    } catch (error) {
      failure = explain(error);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    void refresh();
    return () => {
      if (searchTimer !== null) {
        clearTimeout(searchTimer);
      }
    };
  });
</script>

<form class="announce" onsubmit={publish} data-testid="admin-announcements">
  <div class="editor" data-rcord-protected="compose">
    <label class="ui-form-label">
      Titre <span class="counter" class:over={titleLength > TITLE_MAX}>{titleLength} / {TITLE_MAX}</span>
      <input use:formatField={{ title: true }} class="ui-field" type="text" maxlength={TITLE_MAX + 20} bind:value={title} data-testid="announce-title" />
    </label>
    <label class="ui-form-label">
      Message (Markdown) <span class="counter" class:over={bodyLength > BODY_MAX}>{bodyLength} / {BODY_MAX}</span>
      <textarea use:formatField class="ui-field" rows="6" bind:value={body} data-testid="announce-body"></textarea>
    </label>
    <fieldset class="choices">
      <legend>Sévérité</legend>
      {#each SEVERITIES as entry (entry.value)}
        <label class="choice">
          <input type="radio" name="announce-severity" value={entry.value} bind:group={severity} data-testid={`announce-severity-${entry.value}`} />
          <span><strong>{entry.label}</strong><small>{entry.hint}</small></span>
        </label>
      {/each}
    </fieldset>
    <fieldset class="choices">
      <legend>Destinataires</legend>
      <label class="choice">
        <input type="radio" name="announce-audience" value="everyone" bind:group={audience} data-testid="announce-everyone" />
        <span><strong>Tous les utilisateurs</strong><small>Envoi par lots de 100, une annonce générale par minute au plus.</small></span>
      </label>
      <label class="choice">
        <input type="radio" name="announce-audience" value="one" bind:group={audience} data-testid="announce-one" />
        <span><strong>Un compte précis</strong><small>Message ciblé dans le fil officiel de ce compte.</small></span>
      </label>
    </fieldset>
    {#if audience === "one"}
      <label class="ui-form-label">
        Compte destinataire
        <input class="ui-field" type="search" bind:value={lookup} oninput={search} placeholder="Nom d'utilisateur" data-testid="announce-target" />
      </label>
      {#if matches.length > 0}
        <ul class="matches">
          {#each matches as entry (entry.user.id)}
            <li><button type="button" class="button-quiet" onclick={() => choose(entry)}>{displayName(entry.user)} <small>@{entry.user.username}</small></button></li>
          {/each}
        </ul>
      {/if}
      {#if target !== null}
        <p class="ui-hint" data-testid="announce-target-chosen">Destinataire : {displayName(target.user)} (@{target.user.username})</p>
      {/if}
    {/if}
    {#if markup}
      <p class="ui-alert danger" role="alert">Le HTML brut est refusé : écrivez en Markdown.</p>
    {/if}
    {#if scripted}
      <p class="ui-alert danger" role="alert">Les liens javascript:, vbscript: et data:text/html sont refusés.</p>
    {/if}
    <div class="ui-actions">
      <button class="button-primary" type="submit" disabled={!ready} data-testid="announce-submit">
        {busy ? "Publication…" : "Publier l'annonce"}
      </button>
      {#if notice}
        <span class="saved" role="status" data-testid="announce-sent">{notice}</span>
      {/if}
    </div>
    {#if failure}
      <p class="ui-alert danger" role="alert" data-testid="announce-error">{failure}</p>
    {/if}
  </div>
  <div class="preview" aria-label="Aperçu de l'annonce" data-testid="announce-preview">
    <p class="preview-label">Aperçu dans le fil officiel</p>
    <RichMessage id={previewId} content={preview} authorName="rcord" official context={PLAIN_CONTEXT} />
  </div>
</form>

<h4 class="history-title">Historique des annonces</h4>
{#if history.length === 0}
  <p class="ui-hint">Aucune annonce envoyée pour l'instant.</p>
{:else}
  <ul class="history" data-testid="announce-history">
    {#each history as entry (entry.id)}
      <li>
        <span class="pill" data-severity={entry.severity}>{SEVERITIES.find((level) => level.value === entry.severity)?.label ?? entry.severity}</span>
        <strong data-testid="announce-history-title"><EmbedMarkdown text={entry.title} context={PLAIN_CONTEXT} inline /></strong>
        <span class="meta">
          {formatDate(entry.created_at)} · {entry.target_user_id === null ? "tous les comptes" : "compte ciblé"} · {entry.recipient_count} destinataire{entry.recipient_count > 1 ? "s" : ""}
        </span>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .announce {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 16px;
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .counter {
    float: right;
    color: var(--rcord-text-faint, var(--text-muted));
    font-weight: 400;
  }
  .counter.over {
    color: var(--rcord-text-danger, #f87171);
  }
  .choices {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    margin-bottom: 4px;
    color: var(--rcord-text-muted, var(--text-muted));
    font-size: 0.75rem;
    font-weight: 700;
    text-transform: uppercase;
  }
  .choice {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .choice span {
    display: flex;
    flex-direction: column;
  }
  .choice small,
  .matches small {
    color: var(--rcord-text-faint, var(--text-muted));
  }
  .matches {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .preview {
    min-width: 0;
    padding: 10px 0;
    border: 1px solid var(--rcord-border-subtle, rgba(255, 255, 255, 0.08));
    border-radius: var(--rcord-radius-md, 8px);
    background-color: var(--rcord-bg-primary, var(--bg-primary));
  }
  .preview-label {
    margin: 0 12px 6px;
    color: var(--rcord-text-faint, var(--text-muted));
    font-size: 0.75rem;
    text-transform: uppercase;
  }
  .saved {
    color: var(--rcord-text-success, #22c55e);
  }
  .history-title {
    margin: 16px 0 8px;
  }
  .history {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .history li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 8px;
  }
  .pill {
    padding: 0 8px;
    border-radius: var(--rcord-radius-pill, 999px);
    background-color: var(--rcord-bg-accent-soft, rgba(99, 102, 241, 0.2));
    font-size: 0.75rem;
  }
  .pill[data-severity="maintenance"] {
    background-color: var(--rcord-bg-warning-soft, rgba(245, 158, 11, 0.2));
  }
  .pill[data-severity="security"] {
    background-color: var(--rcord-bg-danger-soft, rgba(244, 63, 94, 0.2));
  }
  .meta {
    color: var(--rcord-text-faint, var(--text-muted));
    font-size: 0.8125rem;
  }
  @media (max-width: 767px) {
    .announce {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
