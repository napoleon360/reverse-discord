<script lang="ts">
  import { untrack } from "svelte";
  import { describeActivityError } from "../../lib/activities";
  import { ACTIVITY_DESCRIPTION_MAX, ACTIVITY_ENTRY_URL_MAX, ACTIVITY_SEATS_MAX, configureActivity } from "../../lib/activityApps";
  import type { ActivityApproval, Application } from "../../lib/appTypes";
  import { formatDate } from "../../lib/format";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { application: Application; onsaved: (application: Application) => void };

  const APPROVALS: Record<ActivityApproval, { label: string; tone: string; detail: string }> = {
    none: {
      label: "Non soumise",
      tone: "",
      detail: "Renseignez une adresse d'entrée et activez l'activité pour la soumettre à l'administrateur de l'instance.",
    },
    pending: {
      label: "En attente d'approbation",
      tone: "warning",
      detail: "L'administrateur de l'instance doit approuver cette adresse avant qu'elle n'apparaisse dans le lanceur d'activités.",
    },
    approved: {
      label: "Approuvée",
      tone: "success",
      detail: "L'activité apparaît dans le lanceur tant qu'elle reste activée.",
    },
    rejected: {
      label: "Refusée ou révoquée",
      tone: "danger",
      detail: "L'administrateur a refusé ou retiré cette adresse. Modifiez-la pour la soumettre de nouveau.",
    },
  };

  let { application, onsaved }: Props = $props();

  const initial = untrack(() => application.activity ?? null);

  let enabled = $state(initial?.enabled === true);
  let entryUrl = $state(initial?.entry_url ?? "");
  let description = $state(initial?.description ?? "");
  let seats = $state(String(initial?.max_players ?? 8));
  let busy = $state(false);
  let message = $state<{ text: string; error: boolean } | null>(null);

  const current = $derived(application.activity ?? null);
  const approval = $derived(APPROVALS[current?.approval ?? "none"]);
  const seatCount = $derived(Number(seats));
  const seatsValid = $derived(Number.isInteger(seatCount) && seatCount >= 1 && seatCount <= ACTIVITY_SEATS_MAX);
  const moved = $derived(entryUrl.trim() !== (current?.entry_url ?? ""));

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || !seatsValid) {
      return;
    }
    const address = entryUrl.trim();
    if (enabled && address === "") {
      message = { text: "Indiquez l'adresse d'entrée avant d'activer l'activité.", error: true };
      return;
    }
    busy = true;
    message = null;
    try {
      const updated = await configureActivity(application.id, {
        entry_url: address === "" ? null : address,
        description: description.trim(),
        max_players: seatCount,
        enabled,
      });
      onsaved(updated);
      entryUrl = updated.activity?.entry_url ?? "";
      message = {
        text:
          updated.activity?.approval === "pending"
            ? "Enregistré : l'adresse attend l'approbation de l'administrateur."
            : "Modifications enregistrées.",
        error: false,
      };
    } catch (failure) {
      message = { text: describeActivityError(failure, "Enregistrement impossible : vérifiez les champs."), error: true };
    } finally {
      busy = false;
    }
  }
</script>

<form class="pane" onsubmit={(event) => void save(event)} data-testid="portal-activity" data-approval={current?.approval ?? "none"}>
  <p class="ui-hint">
    Une activité embarquée ouvre votre page web dans une iframe isolée, au sein d'un salon ou d'une conversation. Elle dialogue
    avec rcord par le SDK <code>rcord-embedded-app</code> et ne reçoit jamais le jeton de l'utilisateur.
  </p>

  <div class="status" data-testid="portal-activity-approval">
    <span class={`ui-badge ${approval.tone}`}>{approval.label}</span>
    <span class="ui-hint">
      {approval.detail}
      {#if current?.approval === "approved" && typeof current.reviewed_at === "number"}
        Approuvée le {formatDate(current.reviewed_at)}.
      {/if}
    </span>
  </div>

  <RcordSwitch bind:checked={enabled} label="Proposer cette application comme activité" testid="portal-activity-enabled" />

  <label class="ui-form-label">
    Adresse d'entrée
    <input
      class="ui-field"
      type="url"
      inputmode="url"
      maxlength={ACTIVITY_ENTRY_URL_MAX}
      placeholder="https://jeu.exemple.org/"
      autocomplete="off"
      spellcheck="false"
      bind:value={entryUrl}
      data-testid="portal-activity-url"
    />
  </label>
  <p class="ui-hint">
    HTTPS uniquement, nom de domaine public, sans port, sans identifiants et sans fragment « # » (réservé au jeton du pont).
    {#if moved && current?.approval === "approved"}
      <strong>Modifier l'adresse relance l'approbation et ferme les sessions en cours.</strong>
    {/if}
  </p>

  <label class="ui-form-label">
    Description de l'activité
    <textarea
      class="ui-field"
      rows="2"
      maxlength={ACTIVITY_DESCRIPTION_MAX}
      bind:value={description}
      data-testid="portal-activity-description"
    ></textarea>
  </label>

  <label class="ui-form-label seats">
    Nombre maximal de joueurs
    <input class="ui-field" type="number" min="1" max={ACTIVITY_SEATS_MAX} bind:value={seats} data-testid="portal-activity-seats" />
  </label>

  <div class="ui-actions">
    <button type="submit" class="button-primary" disabled={busy || !seatsValid} data-testid="portal-activity-save">
      {busy ? "Patientez…" : "Enregistrer"}
    </button>
  </div>
  {#if message !== null}
    <p class={`ui-alert ${message.error ? "danger" : "success"}`} role={message.error ? "alert" : "status"} data-testid="portal-activity-message">
      {message.text}
    </p>
  {/if}
</form>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .status {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .seats {
    max-width: 220px;
  }
  textarea {
    resize: vertical;
  }
</style>
