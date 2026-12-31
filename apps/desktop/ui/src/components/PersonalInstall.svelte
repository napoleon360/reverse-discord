<script lang="ts">
  import type { InstallPreview } from "../lib/appTypes";
  import { installPreview } from "../lib/botsApi";
  import { onDispatch } from "../lib/panels";
  import { NEVER_RECEIVED, RECEIVED, USER_APPLICATIONS_UPDATE, installForMe, installRefusal } from "../lib/personalApps";
  import { STEADY_REASON, whenSteady } from "../lib/steady";
  import Icon from "./Icon.svelte";

  type Props = {
    preview: InstallPreview;
    onread: (preview: InstallPreview) => void;
    ongone: () => void;
  };

  let { preview, onread, ongone }: Props = $props();

  let steady = $state(false);
  let busy = $state(false);
  let failure = $state<string | null>(null);
  let fresh = $state(false);
  let turn = 0;

  const installed = $derived(preview.personal?.installed === true);

  $effect(() => (installed ? undefined : whenSteady((ready) => (steady = ready))));

  $effect(() =>
    onDispatch((event) => {
      if (event === USER_APPLICATIONS_UPDATE && !busy) {
        void reread();
      }
    }),
  );

  async function reread(): Promise<void> {
    const mine = ++turn;
    try {
      const read = await installPreview(preview.id);
      if (mine === turn) {
        onread(read);
      }
    } catch (error) {
      if (mine === turn && installRefusal(error).kind === "gone") {
        ongone();
      }
    }
  }

  async function install(): Promise<void> {
    if (busy || !steady || installed) {
      return;
    }
    busy = true;
    failure = null;
    try {
      await installForMe(preview);
      fresh = true;
      await reread();
    } catch (error) {
      const refusal = installRefusal(error);
      failure = refusal.text;
      if (refusal.kind !== "other") {
        await reread();
      }
    } finally {
      busy = false;
    }
  }
</script>

<section class="personal" aria-labelledby={`personal-title-${preview.id}`} data-testid="personal-install">
  <h3 id={`personal-title-${preview.id}`}>L'installer pour vous</h3>
  {#if installed}
    <p class={fresh ? "ui-alert success" : "ui-hint"} role="status" data-testid="personal-installed">
      {preview.name} est installée pour vous : tapez « / » dans un salon, un message privé ou un groupe. Pour la retirer : Paramètres,
      Connexions & Applications autorisées.
    </p>
  {:else}
    <p class="ui-hint">
      Ses commandes vous suivent dans vos salons, vos messages privés et vos groupes, même là où son robot n'est pas. Les
      personnes présentes voient ses réponses publiques avec « Utilisé par » et votre nom.
    </p>
    <p class="ui-hint">À chaque commande, elle reçoit :</p>
    <ul>
      {#each RECEIVED as line (line)}
        <li><Icon name="check" size={14} />{line}</li>
      {/each}
    </ul>
    <p class="ui-hint">{NEVER_RECEIVED}</p>
    <button
      type="button"
      class="button-primary"
      aria-describedby={`personal-wait-${preview.id}`}
      disabled={!steady || busy}
      onclick={() => void install()}
      data-testid="personal-install-accept"
    >
      {busy ? "Installation…" : "Installer pour moi"}
    </button>
    <span class="sr-only" id={`personal-wait-${preview.id}`}>{steady ? "" : STEADY_REASON}</span>
  {/if}
  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="personal-install-error">{failure}</p>
  {/if}
</section>

<style>
  .personal {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    align-self: stretch;
    gap: 8px;
    padding-top: 12px;
    border-top: 1px solid var(--border-subtle);
    text-align: left;
  }
  h3 {
    margin: 0;
    color: var(--text-strong);
    font-size: 1rem;
  }
  p {
    margin: 0;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: baseline;
    gap: 6px;
    color: var(--text-normal);
    font-size: 0.875rem;
  }
</style>
