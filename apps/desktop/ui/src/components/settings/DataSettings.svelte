<script lang="ts">
  import { onMount } from "svelte";
  import { readOwn } from "../../lib/look";
  import SecuritySettings from "../SecuritySettings.svelte";

  type Props = { onprivacy?: () => void };

  let { onprivacy }: Props = $props();

  let keys = $state(0);
  let studio = $state(false);

  onMount(() => {
    try {
      keys = Object.keys(localStorage).filter((key) => key.startsWith("rcord.")).length;
      studio = readOwn("rcord.customCss.compiled") !== null;
    } catch {
      keys = 0;
    }
  });
</script>

<div class="pane" data-testid="settings-panel-data">
  <SecuritySettings part="export" {onprivacy} />
  <fieldset class="ui-section">
    <legend>Données gardées sur cet appareil</legend>
    <p class="ui-hint" data-testid="data-local-summary">
      {keys} réglage{keys > 1 ? "s" : ""} locaux (préférences d'affichage, de son, d'accessibilité, de raccourcis et du
      mode streamer){studio ? ", ainsi que votre CSS personnalisé et votre image de fond" : ""}. Ils ne quittent jamais
      ce poste et ne sont pas inclus dans l'export : videz-les depuis Paramètres, Avancé. L'apparence, les thèmes,
      l'image de fond, les packs de sons et les plugins sont rangés par compte : ils restent ici quand vous vous
      déconnectez. Pour les effacer d'ici : Paramètres, Apparence & Thèmes, « Effacer ma personnalisation de cet
      appareil ». Ils s'effacent aussi si vous retirez ou supprimez le compte.
    </p>
  </fieldset>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
</style>
