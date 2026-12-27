<script lang="ts">
  import { plainName } from "../lib/callNames";
  import { displayName } from "../lib/format";
  import { DEPARTURE_MS, FAILURE_MS } from "../lib/mediaGate";
  import {
    CLEAR_CALL,
    SEAL_LEFT_OUT,
    doubledNote,
    outsideNote,
    robotNote,
    sealState,
    sealView,
    strangerNote,
    verifyWanted,
  } from "../lib/sealView";
  import { voiceModerationRights } from "../lib/sharedActions";
  import { app, findUser } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { plain?: boolean };

  const RELAY_NOTE =
    "La liaison directe n'aboutit pas et le relais de secours du serveur ne répond pas : vérifiez votre réseau, puis rejoignez l'appel. Rien n'est envoyé en clair.";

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
  const names = $derived(outside.map(nameOf));
  const strangers = $derived($sealState?.strangers ?? []);
  const removable = $derived(outside.length > 0 && outside.every((userId) => voiceModerationRights($app, userId).move));
  const waiting = $derived(outside.join(" "));
  const foreign = $derived(strangers.join(" "));
  let overdue = $state("");
  let lasting = $state("");
  const missing = $derived(waiting === "" || overdue !== waiting ? null : $sealState?.agreed ? outsideNote(names, removable) : SEAL_LEFT_OUT);
  const blocked = $derived(
    sealed &&
      (($app.voice.link === "failed" && $app.voice.transport !== "relay") ||
        Object.entries($app.voice.peers).some(
          ([userId, status]) => status === "failed" && !$app.voice.relayPeers.includes(userId),
        )),
  );
  const notes = $derived(
    [
      foreign === "" || lasting !== foreign ? null : strangerNote(strangers.map(nameOf)),
      doubledNote(($sealState?.doubled ?? []).map(nameOf)),
      missing,
      blocked ? RELAY_NOTE : null,
      robotNote(robots),
    ].filter((note) => note !== null),
  );

  function nameOf(userId: string): string {
    return plainName($app.memberProfiles[userId]?.nick ?? displayName(findUser($app, userId), userId), `compte ${userId}`);
  }

  $effect(() => {
    const late = waiting;
    if (late === "") {
      return;
    }
    const timer = setTimeout(() => (overdue = late), FAILURE_MS);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const late = foreign;
    if (late === "") {
      return;
    }
    const timer = setTimeout(() => (lasting = late), DEPARTURE_MS);
    return () => clearTimeout(timer);
  });
</script>

<section class="seal {view?.phase ?? 'clear'}" class:plain aria-label={plain ? "Chiffrement, sur la scène de l'appel" : "Chiffrement de l'appel"} data-testid="call-seal" data-phase={view?.phase ?? "clear"}>
  <p class="line" title={view?.detail ?? CLEAR_CALL.detail}>
    <Icon name={view === null || view.phase === "failed" || view.phase === "suspect" ? "alert" : view.phase === "pending" || view.phase === "switching" ? "hourglass" : "shield"} size={14} />
    <span data-testid="call-seal-label">{view?.label ?? CLEAR_CALL.label}</span>
    <span class="sr-only">{view?.detail ?? CLEAR_CALL.detail}</span>
    {#if view !== null}
      <button
        type="button"
        class="button-quiet ui-compact verify"
        data-testid="call-seal-verify"
        onclick={() => verifyWanted.set(plain ? "stage" : "dock")}
      >
        Vérifier
      </button>
    {/if}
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
  .verify {
    flex: none;
    margin-left: auto;
  }
  .ready .line {
    color: var(--rcord-text-success);
  }
  .pending .line {
    color: var(--rcord-text-warning);
  }
  .failed .line,
  .suspect .line {
    color: var(--rcord-text-danger);
    font-weight: 700;
  }
  .plain {
    color: var(--rcord-stage-text-muted);
  }
  .plain.ready .line {
    color: var(--rcord-stage-success);
  }
  .plain.pending .line {
    color: var(--rcord-stage-warning);
  }
  .plain.failed .line,
  .plain.suspect .line {
    color: var(--rcord-stage-danger);
  }
  .plain .verify {
    border-color: var(--rcord-stage-border);
    background-color: var(--rcord-stage-control);
    color: var(--rcord-stage-text);
  }
  .plain .verify:hover {
    background-color: var(--rcord-stage-control-hover);
    color: var(--rcord-stage-text);
  }
</style>
