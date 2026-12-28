<script lang="ts">
  import { onMount } from "svelte";
  import { approveApplication, contactApplicant, memberApplications, rejectApplication } from "../../lib/admission";
  import {
    CONTACT_MAX,
    REASON_MAX,
    SOURCE_LABELS,
    STATUS_LABELS,
    answerText,
    personName,
  } from "../../lib/admissionModel";
  import type { ApplicationStatus, MemberApplication } from "../../lib/admissionModel";
  import type { Id } from "../../lib/api";
  import { motion } from "../../lib/avatarMotion";
  import { accentColor, avatarPicture, formatDate, initials } from "../../lib/format";
  import { onDispatch } from "../../lib/panels";
  import RcordSelect from "../RcordSelect.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  type Filter = ApplicationStatus | "all";

  const FILTERS: readonly { value: Filter; label: string }[] = [
    { value: "pending", label: "En attente" },
    { value: "approved", label: "Acceptées" },
    { value: "rejected", label: "Refusées" },
    { value: "withdrawn", label: "Retirées" },
    { value: "expired", label: "Expirées" },
    { value: "all", label: "Toutes" },
  ];

  let filter = $state<Filter>("pending");
  let listed = $state<MemberApplication[] | null>(null);
  let pending = $state(0);
  let next = $state<Id | null>(null);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);
  let opened = $state<{ id: Id; step: "reject" | "contact" } | null>(null);
  let written = $state("");
  let turn = 0;

  async function load(before: Id | null = null): Promise<void> {
    turn += 1;
    const mine = turn;
    const page = await memberApplications(guildId, filter === "all" ? null : filter, before);
    if (mine !== turn) {
      return;
    }
    if (!page.ok) {
      failure = page.error;
      return;
    }
    failure = null;
    pending = page.value.pending;
    next = page.value.next_before ?? null;
    listed = before === null ? page.value.applications : [...(listed ?? []), ...page.value.applications];
  }

  onMount(() => {
    void load();
    return onDispatch((event, payload) => {
      if (event === "GUILD_APPLICATIONS_UPDATE" && payload.guild_id === guildId && !busy) {
        void load();
      }
    });
  });

  function choose(value: Filter): void {
    filter = value;
    listed = null;
    opened = null;
    notice = null;
    void load();
  }

  function open(id: Id, step: "reject" | "contact"): void {
    opened = opened?.id === id && opened.step === step ? null : { id, step };
    written = "";
    notice = null;
  }

  async function settle(task: () => Promise<{ ok: true } | { ok: false; error: string }>, done: string): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    notice = null;
    const outcome = await task();
    busy = false;
    if (outcome.ok) {
      opened = null;
      written = "";
      notice = done;
    }
    await load();
    if (!outcome.ok) {
      failure = outcome.error;
    }
  }

  function approve(application: MemberApplication): void {
    void settle(() => approveApplication(guildId, application.id), `${personName(application.applicant)} fait maintenant partie du serveur.`);
  }

  function reject(event: SubmitEvent, application: MemberApplication): void {
    event.preventDefault();
    void settle(
      () => rejectApplication(guildId, application.id, written.trim()),
      `Candidature de ${personName(application.applicant)} refusée.`,
    );
  }

  function contact(event: SubmitEvent, application: MemberApplication): void {
    event.preventDefault();
    const content = written.trim();
    if (content !== "") {
      void settle(
        () => contactApplicant(guildId, application.id, content),
        `Message envoyé. Si ${personName(application.applicant)} vous répond, la conversation s'ouvrira dans vos messages privés.`,
      );
    }
  }
</script>

<div class="pane" data-testid="guild-applications">
  <div class="top">
    <p class="ui-hint" role="status">
      {pending === 0 ? "Aucune candidature en attente." : `${pending} candidature${pending > 1 ? "s" : ""} en attente.`}
    </p>
    <div class="filter">
      <RcordSelect value={filter} options={FILTERS} label="Filtrer les candidatures" testid="applications-filter" compact onchange={choose} />
    </div>
  </div>
  <p class="ui-hint">
    Les réponses sont réservées à l'équipe et s'effacent 30 jours après la décision. La personne n'apprend jamais qui a accepté ou refusé ; « Contacter » lui écrit en votre nom.
  </p>
  {#if failure}
    <p class="ui-alert danger" role="alert" data-testid="applications-error">{failure}</p>
    <div class="ui-actions"><button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button></div>
  {:else if notice}
    <p class="ui-alert success" role="status" data-testid="applications-notice">{notice}</p>
  {/if}
  {#if listed === null && failure === null}
    <p class="ui-hint" role="status">Chargement…</p>
  {:else if listed !== null && listed.length === 0}
    <p class="ui-empty">Aucune candidature dans cette liste.</p>
  {:else if listed !== null}
    <ul>
      {#each listed as application (application.id)}
        {@const name = personName(application.applicant)}
        {@const picture = avatarPicture(application.applicant.avatar_url, { motion: $motion })}
        <li data-testid="member-application" data-status={application.status} aria-label={`Candidature de ${name}`}>
          <div class="who">
            <span class="portrait" aria-hidden="true" style:background-color={picture === null ? accentColor(application.applicant.id) : undefined}>
              {#if picture !== null}<img src={picture} alt="" loading="lazy" />{:else}{initials(name)}{/if}
            </span>
            <span class="names">
              <strong>{name}</strong>
              <small>@{application.applicant.username} · {SOURCE_LABELS[application.source]} · {formatDate(application.created_at)}</small>
            </span>
            <span
              class="ui-badge"
              class:success={application.status === "approved"}
              class:danger={application.status === "rejected"}
              class:warning={application.status === "pending"}
            >
              {STATUS_LABELS[application.status]}
            </span>
          </div>
          {#if (application.answers ?? []).length > 0}
            <dl>
              {#each application.answers ?? [] as answer, index (index)}
                <dt>{answer.question}</dt>
                <dd>{answerText(answer)}</dd>
              {/each}
            </dl>
          {/if}
          {#if application.status !== "pending" && application.reviewer !== undefined}
            <p class="ui-hint">
              Décision de {personName(application.reviewer)}{application.decided_at === undefined ? "" : `, le ${formatDate(application.decided_at)}`}{application.note ? ` : ${application.note}` : "."}
            </p>
          {/if}
          {#if application.contacted_at !== undefined}
            <p class="ui-hint">Contact par {personName(application.contacted_by)}, le {formatDate(application.contacted_at)}.</p>
          {/if}
          {#if application.status === "pending"}
            <div class="ui-actions start">
              <button type="button" class="button-primary ui-compact" disabled={busy} data-testid="application-approve" aria-label={`Approuver ${name}`} onclick={() => approve(application)}>
                Approuver
              </button>
              <button
                type="button"
                class="button-danger ui-compact"
                disabled={busy}
                aria-expanded={opened?.id === application.id && opened.step === "reject"}
                data-testid="application-reject"
                aria-label={`Refuser ${name}`}
                onclick={() => open(application.id, "reject")}
              >
                Refuser
              </button>
              <button
                type="button"
                class="button-quiet ui-compact"
                disabled={busy}
                aria-expanded={opened?.id === application.id && opened.step === "contact"}
                data-testid="application-contact"
                aria-label={`Contacter ${name}`}
                onclick={() => open(application.id, "contact")}
              >
                Contacter
              </button>
            </div>
          {/if}
          {#if opened?.id === application.id && opened.step === "reject"}
            <form onsubmit={(event) => reject(event, application)}>
              <label class="ui-form-label">
                Motif (facultatif), montré à la personne
                <textarea class="ui-field" rows="2" maxlength={REASON_MAX} bind:value={written} data-testid="application-reason"></textarea>
              </label>
              <p class="ui-hint">Elle pourra postuler de nouveau après 24 heures.</p>
              <div class="ui-actions">
                <button type="submit" class="button-danger ui-compact" disabled={busy} data-testid="application-reject-confirm">Refuser la candidature</button>
              </div>
            </form>
          {:else if opened?.id === application.id}
            <form onsubmit={(event) => contact(event, application)}>
              <label class="ui-form-label">
                Votre message
                <textarea class="ui-field" rows="3" maxlength={CONTACT_MAX} bind:value={written} data-testid="application-message"></textarea>
              </label>
              <p class="ui-hint">
                Il part en message privé à votre nom, avec la mention « À propos de votre candidature ». Selon ses réglages, la
                personne peut ne pas le recevoir : rcord ne vous le dira pas.
              </p>
              <div class="ui-actions">
                <button type="submit" class="button-primary ui-compact" disabled={busy || written.trim() === ""} data-testid="application-contact-confirm">Envoyer</button>
              </div>
            </form>
          {/if}
        </li>
      {/each}
    </ul>
    {#if next !== null}
      <div class="ui-actions">
        <button type="button" class="button-quiet" onclick={() => void load(next)}>Afficher la suite</button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .filter {
    width: min(14rem, 100%);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }
  .who {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .portrait {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.8125rem;
    font-weight: 700;
  }
  .portrait img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .names {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .names strong {
    color: var(--text-strong);
  }
  .names small {
    color: var(--text-muted);
  }
  dl {
    margin: 0;
  }
  dt {
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  dd {
    margin: 0 0 8px;
    color: var(--text-normal);
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  textarea {
    resize: vertical;
  }
  .start {
    flex-wrap: wrap;
    justify-content: flex-start;
  }
  @media (max-width: 767px) {
    li button {
      min-height: 44px;
    }
  }
</style>
