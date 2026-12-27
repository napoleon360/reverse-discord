<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { ApiError, request } from "../lib/api";
  import type { Id, User } from "../lib/api";
  import { createReport } from "../lib/apiExtra";
  import { escapeLayer } from "../lib/escapeStack";
  import { displayName } from "../lib/format";
  import { attempt } from "../lib/lateActions";
  import { portal } from "../lib/portal";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Place = { id: Id; name: string };

  let { sender, onclose }: { sender: User; onclose: () => void } = $props();

  const REASON_MAX = 512;

  let phase = $state<"loading" | "ready" | "failed">("loading");
  let found = $state<Place[]>([]);
  let choosing = $state(false);
  let chosen = $state<Id | null>(null);
  let reason = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let sentTo = $state<string | null>(null);

  const name = $derived(displayName(sender));
  const places = $derived(found.filter((place) => $app.guilds.some((guild) => guild.id === place.id)));
  const only = $derived(!choosing && places.length === 1 ? places[0] : null);
  const place = $derived(only ?? places.find((entry) => entry.id === chosen) ?? null);

  async function load(): Promise<void> {
    phase = "loading";
    try {
      found = (await request<{ guilds: Place[] }>("GET", `/users/${sender.id}/mutuals`)).guilds;
      choosing ||= found.length > 1;
      phase = "ready";
    } catch (failure) {
      found = [];
      phase = failure instanceof ApiError && failure.status === 404 ? "ready" : "failed";
    }
  }

  onMount(() => {
    void load();
  });

  function close(): void {
    if (!busy) {
      onclose();
    }
  }

  function takeFocus(node: HTMLElement): void {
    node.focus();
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const target = place;
    const words = reason.trim();
    if (busy || target === null || words === "") {
      return;
    }
    busy = true;
    error = null;
    let gone = false;
    const outcome = await attempt(
      async () => {
        try {
          return await createReport(target.id, { target_user_id: sender.id, reason: words });
        } catch (failure) {
          gone = failure instanceof ApiError && (failure.status === 403 || failure.status === 404);
          throw failure;
        }
      },
      {
        400: "Indiquez une raison de 1 à 512 caractères.",
        403: `Rien n'a été envoyé : vous n'avez plus accès à ${target.name}.`,
        404: `Rien n'a été envoyé : vous n'avez plus accès à ${target.name}, ou ce compte n'existe plus.`,
        429: "Rien n'a été envoyé : vous avez fait trop de signalements. Réessayez plus tard.",
      },
    );
    busy = false;
    if (outcome.ok) {
      sentTo = target.name;
      return;
    }
    error = outcome.error;
    if (gone) {
      chosen = null;
      await load();
    }
  }
</script>

<div class="ui-overlay" use:portal use:escapeLayer={close}>
  <button type="button" class="ui-backdrop" tabindex="-1" aria-label="Fermer le signalement" onclick={close}></button>
  <div
    class="ui-dialog panel"
    data-rcord-protected="compose"
    role="dialog"
    aria-modal="true"
    aria-labelledby="request-report-title"
    data-testid="request-report"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark danger" aria-hidden="true"><Icon name="flag" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="request-report-title">Signaler {name}</h2>
        <p class="ui-dialog-subtitle">Rien ne part avant votre confirmation</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={close}>
        <Icon name="close" size={18} />
      </button>
    </header>
    {#if sentTo !== null}
      <div class="ui-dialog-body">
        <p class="ui-alert success" role="status" data-testid="request-report-done">
          <Icon name="check" size={16} />
          <span>Signalement envoyé à {sentTo}. {name} n'en est pas averti et la demande reste dans votre dossier.</span>
        </p>
      </div>
      <div class="ui-dialog-foot">
        <button type="button" class="button-primary" onclick={close} use:takeFocus>Fermer</button>
      </div>
    {:else}
      <form class="form" onsubmit={submit}>
        <div class="ui-dialog-body">
          {#if error !== null}
            <p class="ui-alert danger" role="alert" data-testid="request-report-error">{error}</p>
          {/if}
          {#if phase === "loading"}
            <p class="ui-empty" role="status">Recherche des serveurs en commun…</p>
          {:else if phase === "failed"}
            <div class="state" role="alert">
              <p>Impossible de charger vos serveurs en commun. Vérifiez votre connexion.</p>
              <button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button>
            </div>
          {:else if places.length === 0}
            <p class="text" data-testid="request-report-nowhere">
              Vous n'avez aucun serveur en commun avec {name}. Un signalement est lu par les modérateurs d'un serveur que
              vous partagez : il ne peut donc pas être envoyé. Vous pouvez ignorer la demande ou bloquer cette personne.
            </p>
          {:else}
            {#if only !== null}
              <p class="text" data-testid="request-report-place">Destinataire : le serveur <strong>{only.name}</strong></p>
            {:else}
              <fieldset class="places">
                <legend>Quel serveur doit recevoir le signalement ?</legend>
                {#each places as entry (entry.id)}
                  <label class="ui-choice">
                    <input
                      type="radio"
                      name="request-report-place"
                      value={entry.id}
                      disabled={busy}
                      data-testid="request-report-choice"
                      bind:group={chosen}
                    />
                    <span>{entry.name}</span>
                  </label>
                {/each}
              </fieldset>
            {/if}
            <label class="ui-form-label">
              Raison du signalement
              <textarea
                class="ui-field"
                data-testid="request-report-reason"
                bind:value={reason}
                maxlength={REASON_MAX}
                rows="4"
                required
                disabled={busy}
              ></textarea>
            </label>
            <section class="sent" aria-labelledby="request-report-sent">
              <h3 id="request-report-sent">Ce qui sera envoyé</h3>
              <ul>
                <li>le compte signalé : {name} (@{sender.username})</li>
                <li>votre compte, comme auteur du signalement</li>
                <li>la raison écrite ci-dessus</li>
                <li>la date et l'heure</li>
              </ul>
              <p>
                <strong>Rien du message privé n'est transmis</strong> : ni son texte, ni ses fichiers, ni le fait que cette
                personne vous a écrit. Pour citer un passage, recopiez-le vous-même dans la raison.
              </p>
              <p>
                Lecteurs : les modérateurs {place === null ? "du serveur choisi" : `du serveur « ${place.name} »`} et les
                administrateurs de cette instance. Si {name} en fait partie, cette personne lira aussi le signalement.
              </p>
            </section>
          {/if}
        </div>
        <div class="ui-dialog-foot">
          {#if phase === "ready" && places.length > 0}
            <button type="button" class="button-quiet" disabled={busy} onclick={close}>Annuler</button>
            <button
              type="submit"
              class="button-danger"
              data-testid="request-report-send"
              disabled={busy || place === null || reason.trim() === ""}
            >
              <Icon name="flag" size={16} />
              {busy ? "Envoi…" : "Envoyer le signalement"}
            </button>
          {:else}
            <button type="button" class="button-quiet" onclick={close}>Fermer</button>
          {/if}
        </div>
      </form>
    {/if}
  </div>
</div>

<style>
  .panel {
    width: min(520px, 100%);
  }
  .form {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .text,
  .state p,
  .sent p {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .text strong,
  .sent strong {
    color: var(--text-strong);
  }
  .state {
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: flex-start;
  }
  .places {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .places legend {
    margin-bottom: 6px;
    padding: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 600;
  }
  .places span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  textarea {
    font: inherit;
    font-size: 0.875rem;
    resize: vertical;
  }
  .sent {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .sent h3 {
    margin: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
  }
  .sent ul {
    margin: 0;
    padding-left: 18px;
    color: var(--text-normal);
    font-size: 0.875rem;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  @media (max-width: 767px) {
    .ui-dialog-foot button,
    .ui-dialog-head button,
    .state button {
      min-height: 44px;
    }
    .ui-dialog-head button {
      min-width: 44px;
    }
  }
</style>
