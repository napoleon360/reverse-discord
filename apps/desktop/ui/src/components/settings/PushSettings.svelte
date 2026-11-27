<script lang="ts">
  import { onMount } from "svelte";
  import { PUSH_LABELS, disablePush, enablePush, pushStatus, testPush } from "../../lib/webPush";
  import type { PushStatus } from "../../lib/webPush";
  import RcordSwitch from "../RcordSwitch.svelte";

  let status = $state<PushStatus>({ support: "unsupported", subscribed: false });
  let busy = $state(false);
  let notice = $state<string | null>(null);

  onMount(() => {
    void pushStatus()
      .then((current) => {
        status = current;
      })
      .catch(() => undefined);
  });

  async function toggle(on: boolean): Promise<void> {
    busy = true;
    notice = null;
    try {
      status = on ? await enablePush() : await disablePush();
      if (on && !status.subscribed) {
        notice = "L'autorisation de notifier n'a pas été accordée.";
      }
    } catch (error) {
      notice = error instanceof Error ? error.message : "L'abonnement push a échoué.";
    } finally {
      busy = false;
    }
  }

  async function sendTest(): Promise<void> {
    busy = true;
    notice = null;
    try {
      const { subscriptions } = await testPush();
      notice = subscriptions > 0 ? "Notification de test envoyée." : "Aucun appareil abonné n'a reçu le test.";
    } catch (error) {
      notice = error instanceof Error ? error.message : "Le test a échoué.";
    } finally {
      busy = false;
    }
  }
</script>

<fieldset class="ui-section" data-testid="push-settings">
  <legend>Notifications push sur cet appareil</legend>
  <RcordSwitch
    label="Recevoir les notifications quand rcord est fermé"
    hint={`${PUSH_LABELS[status.support]} Ne pas déranger, les amis proches, les messages silencieux et les sourdines sont respectés.`}
    checked={status.subscribed}
    disabled={busy || status.support !== "ready"}
    testid="push-toggle"
    onchange={(on) => void toggle(on)}
  />
  {#if status.subscribed}
    <button type="button" class="button-quiet" disabled={busy} data-testid="push-test" onclick={() => void sendTest()}>
      Envoyer une notification de test
    </button>
  {/if}
  {#if notice !== null}
    <p class="ui-hint" role="status" data-testid="push-notice">{notice}</p>
  {/if}
</fieldset>
