<script lang="ts">
  import { onMount } from "svelte";
  import type { VaultPlace } from "../../lib/sessionVault";
  import { sessionVault } from "../../lib/vaultGate";

  const TEXTS: Readonly<Record<VaultPlace | "failed", string>> = {
    opening: "Ouverture du coffre de Windows…",
    vault: "Vos sessions sont gardées dans le coffre de Windows, le Gestionnaire d'identification.",
    page: "Le coffre de Windows n'est pas disponible : vos sessions restent dans les données de rcord, comme avant.",
    mixed: "Le coffre de Windows a refusé au moins une session : elle reste dans les données de rcord, comme avant.",
    failed: "L'emplacement de vos sessions n'a pas pu être lu.",
  };

  let place = $state<VaultPlace | "failed">("opening");

  onMount(() => {
    let stop = (): void => undefined;
    let left = false;
    void sessionVault()
      ?.then((vault) => {
        if (!left) {
          stop = vault.place.subscribe((value) => (place = value));
        }
      })
      .catch(() => (place = "failed"));
    return () => {
      left = true;
      stop();
    };
  });
</script>

<fieldset class="ui-section" data-testid="desktop-sessions">
  <legend>Sessions de cet ordinateur</legend>
  <p
    class={place === "page" || place === "mixed" || place === "failed" ? "ui-alert warning" : "ui-hint"}
    role="status"
    data-testid="desktop-vault-state"
    data-place={place}
  >
    {TEXTS[place]}
  </p>
  <p class="ui-hint" data-testid="desktop-vault-limits">
    {#if place === "vault"}
      Une copie des fichiers de rcord ne donne plus qu'un accès de courte durée. Un programme lancé sous votre compte
      Windows peut encore lire vos sessions.
    {:else}
      Une session gardée dans les données de rcord peut être reprise par qui copie ces fichiers.
    {/if}
  </p>
  <details>
    <summary>En savoir plus</summary>
    <p class="ui-hint">
      Chaque compte a sa propre entrée, sans votre adresse e-mail, gardée sur cet ordinateur seulement. Le jeton de courte
      durée reste dans les données de rcord, et l'ancien fichier peut garder des traces sur le disque. Se déconnecter efface
      l'entrée ; désinstaller rcord ne l'efface pas. Revenir à une version plus ancienne de rcord demande de vous
      reconnecter.
    </p>
  </details>
</fieldset>

<style>
  summary {
    width: fit-content;
    padding: 4px 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    cursor: pointer;
  }
</style>
