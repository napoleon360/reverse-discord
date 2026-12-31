<script lang="ts">
  import { changeSafety } from "../../lib/safetyActions";
  import type { SafetyPatch } from "../../lib/safetyActions";
  import type { SensitiveChoice } from "../../lib/safety";
  import { app } from "../../lib/store";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { onfamily?: () => void };

  let { onfamily }: Props = $props();

  const CHOICES: readonly { value: SensitiveChoice; label: string; help: string }[] = [
    { value: "show", label: "Tout afficher", help: "Aucun média n'est masqué, même marqué sensible." },
    {
      value: "flagged",
      label: "Masquer les médias marqués sensibles (par défaut)",
      help: "Ceux que leur auteur ou un modérateur a marqués, et tous ceux des salons 18+.",
    },
    {
      value: "strangers",
      label: "Masquer aussi les médias des personnes qui ne sont pas vos amis",
      help: "Dans tous les salons, les groupes et les demandes de messages, aperçus de liens compris.",
    },
    { value: "all", label: "Tout masquer avant le clic", help: "Chaque image et chaque vidéo des autres attend votre clic." },
  ];

  let busy = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);

  const safety = $derived($app.safety);
  const sheltered = $derived(safety?.protected === true);

  async function apply(patch: SafetyPatch, done: string): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    notice = null;
    error = await changeSafety(patch);
    notice = error === null ? done : null;
    busy = false;
  }
</script>

{#if safety === null}
  <p class="ui-hint" role="status" data-testid="safety-waiting">Ces réglages s'affichent dès que la connexion en temps réel est établie.</p>
{:else}
  <div class="safety">
    <fieldset class="ui-section" id="settings-anchor-sensitive-media" data-testid="sensitive-media-setting">
      <legend>Médias sensibles</legend>
      <div class="choices" role="radiogroup" aria-label="Médias sensibles">
        {#each CHOICES as choice (choice.value)}
          {#if !(sheltered && choice.value === "show")}
            <label class="ui-choice wide">
              <input
                type="radio"
                name="sensitive-media"
                value={choice.value}
                checked={safety.sensitive_media === choice.value}
                disabled={busy}
                data-testid={`sensitive-${choice.value}`}
                onchange={() => void apply({ sensitive_media: choice.value }, "Réglage des médias enregistré.")}
              />
              <span class="text">
                <strong>{choice.label}</strong>
                <small>{choice.help}</small>
              </span>
            </label>
          {/if}
        {/each}
      </div>
      <p class="ui-hint">
        Un média masqué n'est pas téléchargé avant votre clic.{sheltered
          ? " Votre compte est protégé : les médias sensibles restent toujours masqués au départ."
          : ""}
      </p>
    </fieldset>

    <fieldset class="ui-section" id="settings-anchor-protected-account" data-testid="protected-account-setting">
      <legend>Compte protégé</legend>
      {#key safety}
        <RcordSwitch
          checked={sheltered}
          label="Protéger ce compte"
          hint="Pensé pour les adolescents. Les inconnus passent par les demandes de messages, les médias sensibles sont masqués, les salons 18+ et leurs événements disparaissent, votre activité en cours et votre place dans les classements de parties ne sont montrées qu'à vos amis, et rcord prévient avant chaque lien extérieur."
          disabled={busy || safety.locked}
          testid="protected-account"
          onchange={(on) => void apply({ protected: on }, on ? "Votre compte est protégé." : "Votre compte n'est plus protégé.")}
        />
      {/key}
      <p class="ui-hint">
        rcord ne vérifie pas votre âge et ne demande jamais votre date de naissance : seul ce choix est enregistré.
      </p>
      {#if !sheltered}
        <p class="ui-hint" data-testid="protected-sites">
          Protéger ce compte retire aussitôt vos applications personnelles, et leur accès aux sites à qui vous aviez donné votre
          adresse e-mail ou vos serveurs.
        </p>
      {/if}
      {#if safety.locked}
        <p class="ui-alert warning" data-testid="protected-locked">
          Un parent lié a verrouillé cette protection. Vous pouvez rompre le lien à tout moment dans Espace Famille ; il en
          sera averti.
        </p>
      {/if}
      {#if onfamily !== undefined}
        <div class="ui-actions">
          <button type="button" class="button-quiet" data-testid="open-family" onclick={onfamily}>Ouvrir Espace Famille</button>
        </div>
      {/if}
    </fieldset>

    <fieldset class="ui-section" id="settings-anchor-age" data-testid="age-setting">
      <legend>Salons 18+</legend>
      {#if sheltered}
        <p class="ui-hint" data-testid="age-closed">Un compte protégé ne voit aucun salon 18+.</p>
      {:else if safety.age_confirmed}
        <p class="ui-hint" data-testid="age-given">
          Vous avez déclaré avoir 18 ans ou plus. Retirer cette réponse masque de nouveau, sur tous vos appareils, le contenu
          des salons 18+.
        </p>
        <div class="ui-actions">
          <button
            type="button"
            class="button-secondary"
            disabled={busy}
            data-testid="age-revoke"
            onclick={() => void apply({ age_confirmed: false }, "Votre réponse est retirée.")}
          >
            Retirer ma réponse
          </button>
        </div>
      {:else}
        <p class="ui-hint" data-testid="age-missing">
          Ces salons restent dans vos listes, mais leur contenu, leurs fichiers et leurs notifications ne vous sont pas envoyés
          tant que vous n'avez pas confirmé avoir 18 ans ou plus. La question est posée à l'ouverture du premier salon.
        </p>
        <div class="ui-actions">
          <button
            type="button"
            class="button-secondary"
            disabled={busy}
            data-testid="age-confirm"
            onclick={() => void apply({ age_confirmed: true }, "Votre réponse est enregistrée.")}
          >
            J'ai 18 ans ou plus
          </button>
        </div>
      {/if}
    </fieldset>
    {#if error !== null}
      <p class="ui-alert danger" role="alert" data-testid="safety-error">{error}</p>
    {/if}
    {#if notice !== null}
      <p class="ui-alert success" role="status" data-testid="safety-notice">{notice}</p>
    {/if}
  </div>
{/if}

<style>
  .safety {
    display: flex;
    flex-direction: column;
    gap: 18px;
    margin-top: 18px;
  }
  .choices {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .wide {
    display: flex;
    align-items: flex-start;
    box-sizing: border-box;
    width: 100%;
  }
  .wide input {
    margin-top: 3px;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  small {
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 400;
  }
</style>
