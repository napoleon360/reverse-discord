<script lang="ts">
  import { displayName } from "../lib/format";
  import { FAILURE_MS } from "../lib/mediaGate";
  import { CLEAR_CALL, SEAL_LEFT_OUT, outsideNote, robotNote, sealState, sealView } from "../lib/sealView";
  import { voiceModerationRights } from "../lib/sharedActions";
  import { app, findUser } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { plain?: boolean };

  const RELAY_NOTE =
    "La liaison directe n'aboutit pas, et le relais de secours du serveur ne transporte pas un appel chiffré : vérifiez votre réseau ou choisissez un salon non chiffré.";

  let { plain = false }: Props = $props();

  const sealed = $derived($app.voice.encrypted === true);
  const view = $derived(sealed ? sealView($sealState) : null);
  const robots = $derived(
    sealed
      ? Object.values($app.voiceStates).filter(
          (presence) => presence.channelId === $app.voice.channelId && presence.bot === true,
        ).length
      : 0,
  );
  const outside = $derived($sealState?.outside ?? []);
  const names = $derived(
    outside.map((userId) => $app.memberProfiles[userId]?.nick ?? displayName(findUser($app, userId), userId)),
  );
  const removable = $derived(outside.length > 0 && outside.every((userId) => voiceModerationRights($app, userId).move));
  const waiting = $derived(outside.join(" "));
  let overdue = $state("");
  const missing = $derived(waiting === "" || overdue !== waiting ? null : $sealState?.agreed ? outsideNote(names, removable) : SEAL_LEFT_OUT);
  const blocked = $derived(
    sealed && ($app.voice.link === "failed" || Object.values($app.voice.peers).some((status) => status === "failed")),
  );
  const notes = $derived([missing, blocked ? RELAY_NOTE : null, robotNote(robots)].filter((note) => note !== null));

  $effect(() => {
    const late = waiting;
    if (late === "") {
      return;
    }
    const timer = setTimeout(() => (overdue = late), FAILURE_MS);
    return () => clearTimeout(timer);
  });
</script>

<section class="seal {view?.phase ?? 'clear'}" class:plain aria-label="Chiffrement de l'appel" data-testid="call-seal" data-phase={view?.phase ?? "clear"}>
  <p class="line" title={view?.detail ?? CLEAR_CALL.detail}>
    <Icon name={view === null || view.phase === "failed" ? "alert" : view.phase === "pending" ? "hourglass" : "shield"} size={14} />
    <span data-testid="call-seal-label">{view?.label ?? CLEAR_CALL.label}</span>
    <span class="sr-only">{view?.detail ?? CLEAR_CALL.detail}</span>
  </p>
  {#each notes as note (note)}
    <p class="note" data-testid="call-seal-note">{note}</p>
  {/each}
</section>

<style>
  .seal {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    padding: 6px 10px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: 1.4;
  }
  .plain {
    padding: 0;
    border-bottom: 0;
  }
  .line,
  .note {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .ready .line {
    color: var(--rcord-text-success);
  }
  .pending .line {
    color: var(--rcord-text-warning);
  }
  .failed .line {
    color: var(--rcord-text-danger);
    font-weight: 700;
  }
</style>
