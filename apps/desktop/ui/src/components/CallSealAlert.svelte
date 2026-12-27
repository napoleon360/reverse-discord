<script lang="ts">
  import { onDestroy } from "svelte";
  import { SEAL_FAILURE, SEAL_RETURN, SEAL_STUCK, sealState } from "../lib/sealView";
  import { app } from "../lib/store";
  import { mlsView } from "../lib/voiceMlsStatus";
  import Icon from "./Icon.svelte";

  type Props = { quiet?: boolean };

  const RETURN_SHOWN_MS = 6_000;

  let { quiet = false }: Props = $props();

  let returned = $state(false);
  let failing = false;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const failed = $derived($sealState?.failed === true);
  const stuck = $derived($mlsView.phase === "unavailable" && !$mlsView.retrying);
  const offline = $derived($app.gatewayStatus !== "online");

  function settle(): void {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
  }

  $effect(() => {
    const seal = $sealState;
    if (seal?.failed === true) {
      failing = true;
      returned = false;
      settle();
    } else if (failing && seal?.sending === true && seal.doubled.length === 0) {
      failing = false;
      returned = true;
      settle();
      timer = setTimeout(() => (returned = false), RETURN_SHOWN_MS);
    }
  });

  onDestroy(settle);
</script>

<div class="notice" class:below={offline}>
  <div role={quiet ? undefined : "alert"}>
    {#if failed}
      <p class="ui-alert danger" data-testid="call-seal-alert">
        <Icon name="alert" size={16} />
        <span>{stuck ? SEAL_STUCK : SEAL_FAILURE}</span>
      </p>
    {/if}
  </div>
  <div role={quiet ? undefined : "status"}>
    {#if returned}
      <p class="ui-alert success" data-testid="call-seal-return">
        <Icon name="shield-check" size={16} />
        <span>{SEAL_RETURN}</span>
      </p>
    {/if}
  </div>
</div>

<style>
  .notice {
    position: fixed;
    top: 8px;
    left: 50%;
    z-index: var(--z-banner);
    width: max-content;
    max-width: min(560px, calc(100vw - 32px));
    transform: translateX(-50%);
    pointer-events: none;
  }
  .notice.below {
    top: 72px;
  }
  @media (max-width: 767px) {
    .notice.below {
      top: 200px;
    }
  }
  .ui-alert {
    box-shadow: var(--shadow-lg);
    overflow-wrap: anywhere;
  }
</style>
