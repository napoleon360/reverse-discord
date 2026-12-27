<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import type { Id } from "../lib/api";
  import { plainName, sameName } from "../lib/callNames";
  import { readProof, spoken } from "../lib/callProof";
  import type { ProofView } from "../lib/callProof";
  import { displayName } from "../lib/format";
  import { DEPARTURE_MS } from "../lib/mediaGate";
  import { listed, sealState, sealView } from "../lib/sealView";
  import { app, findUser } from "../lib/store";
  import CallReading from "./CallReading.svelte";
  import Icon from "./Icon.svelte";

  const COPIED_MS = 5_000;
  const COPY_NOTES = {
    yes: "Code copié. Il ne vaudra plus dès qu'une personne arrivera ou partira.",
    no: "La copie a été refusée : lisez le code à l'écran.",
    stale: "Ne comparez plus le code que vous avez copié : il a été retiré ou il a changé.",
  };

  let view = $state<ProofView | null>(null);
  let failed = $state(false);
  let copied = $state<"yes" | "no" | "stale" | null>(null);
  let reading = $state(false);
  let interrupted = $state(false);
  let timer: ReturnType<typeof setTimeout> | null = null;
  let given: string | null = null;

  const proof = $derived($sealState?.proof ?? null);
  const phase = $derived(sealView($sealState).phase);
  const holders = $derived($sealState?.holders ?? []);
  const foreign = $derived(($sealState?.strangers ?? []).join(" "));
  let lasting = $state("");
  const strangers = $derived(foreign !== "" && lasting === foreign ? foreign.split(" ") : []);
  const doubled = $derived($sealState?.doubled ?? []);
  const names = $derived(holders.map((holder) => nameOf(holder.user)));
  const outside = $derived(($sealState?.outside ?? []).map(nameOf));
  const hidden = $derived(
    phase === "alone"
      ? "Aucun code : personne d'autre n'est dans l'appel."
      : phase === "failed"
        ? "Aucun code : la sécurisation de l'appel a échoué."
        : failed
          ? "Le code n'a pas pu être calculé sur cet appareil."
          : "Le code s'affichera quand tous les appareils utiliseront la même clé.",
  );

  $effect(() => {
    const late = foreign;
    if (late === "") {
      return;
    }
    const timer = setTimeout(() => (lasting = late), DEPARTURE_MS);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const current = proof;
    settle();
    view = null;
    failed = false;
    copied = given === null ? null : "stale";
    if (untrack(() => reading)) {
      reading = false;
      interrupted = true;
    }
    if (current === null) {
      return;
    }
    let live = true;
    readProof(current).then(
      (read) => {
        if (live) {
          view = read;
          if (given === read.code.join(" ")) {
            copied = null;
          }
        }
      },
      () => {
        if (live) {
          failed = true;
        }
      },
    );
    return () => {
      live = false;
    };
  });

  function nameOf(userId: Id): string {
    return plainName($app.memberProfiles[userId]?.nick ?? displayName(findUser($app, userId), userId), `compte ${userId}`);
  }

  function accountOf(userId: Id): string {
    const account = findUser($app, userId)?.username;
    return account === undefined ? `compte ${userId}` : `@${plainName(account, userId)}`;
  }

  function read(): void {
    interrupted = false;
    reading = true;
  }

  function settle(): void {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
  }

  async function copy(code: readonly string[]): Promise<void> {
    settle();
    const text = code.join(" ");
    try {
      await navigator.clipboard.writeText(text);
      given = text;
      copied = view?.code.join(" ") === text ? "yes" : "stale";
    } catch {
      copied = "no";
    }
    if (copied !== "stale") {
      timer = setTimeout(() => (copied = null), COPIED_MS);
    }
  }

  onDestroy(settle);
</script>

<section class="block" aria-labelledby="proof-code-title" data-rcord-protected="voice-code" data-testid="call-proof">
  <h3 id="proof-code-title">Code de l'appel</h3>
  {#if view !== null}
    <div class="code">
      <p class="digits" data-testid="call-code">
        {#each view.code as block, index (index)}
          <span aria-hidden="true">{block}</span>
        {/each}
        <span class="sr-only">{spoken(view.code)}</span>
      </p>
      <button type="button" class="button-secondary ui-compact" data-testid="call-code-copy" onclick={() => view !== null && copy(view.code)}>
        <Icon name="copy" size={14} />
        <span>Copier</span>
      </button>
    </div>
  {:else}
    <p class="help" data-testid="call-code-hidden">{hidden}</p>
  {/if}
  <p class="help" role="status" data-testid="call-code-copied">
    {copied === null ? "" : COPY_NOTES[copied]}
  </p>
  {#if view !== null && reading}
    <CallReading code={view.code} onclose={() => (reading = false)} />
  {:else if view !== null}
    <button type="button" class="button-secondary ui-compact guide" data-testid="call-reading-start" onclick={read}>Lire bloc par bloc</button>
  {/if}
  <p class="help" role="status" data-testid="call-reading-interrupted">
    {interrupted ? "La lecture s'est arrêtée : le code a été retiré ou a changé. Reprenez-la du début." : ""}
  </p>
  <p class="help limit" data-testid="call-code-limit">
    <strong>Le code seul ne montre pas une personne en trop</strong> : si un serveur modifié ajoute quelqu'un à l'appel, tous
    lisent encore le même code. Comptez aussi les personnes de la liste ci-dessous et comparez leurs empreintes.
  </p>
  <p class="help">
    Comparez ce code de vive voix, ailleurs que dans rcord : en personne ou au téléphone. S'il est le même chez tous, vos
    appareils utilisent les mêmes clés. Il change à chaque arrivée et à chaque départ.
  </p>
  <p class="help">
    Il ne prouve pas qui se trouve derrière un nom. Il ne protège ni d'un appareil piraté, ni d'une personne qui
    enregistre, ni d'une application rcord modifiée par le serveur.
  </p>
</section>

<section class="block" aria-labelledby="proof-holders-title" data-rcord-protected="voice-code">
  <h3 id="proof-holders-title">Qui détient les clés</h3>
  {#if holders.length === 0}
    <p class="help" data-testid="call-holders-empty">Cet appareil n'a pas encore les clés de l'appel.</p>
  {:else}
    <p class="help" data-testid="call-holders-count">
      {holders.length === 1 ? "Une seule présence : la vôtre." : `${holders.length} présences, la vôtre comprise.`}
    </p>
    <ul class="holders" data-testid="call-holders">
      {#each holders as holder, index (holder.leaf)}
        {@const print = view?.prints.get(holder.leaf)}
        {@const stranger = strangers.includes(holder.user)}
        {@const twice = doubled.includes(holder.user)}
        <li class:alarm={stranger || twice} data-testid="call-holder" data-user-id={holder.user}>
          <p class="who">
            <strong><bdi>{names[index]}</bdi></strong>
            <span class="account"><bdi>{accountOf(holder.user)}</bdi>{holder.own ? " (vous)" : ""}</span>
          </p>
          {#if stranger}
            <p class="flag" data-testid="call-holder-stranger"><Icon name="alert" size={14} /><span>Ce compte n'est pas dans le salon</span></p>
          {/if}
          {#if twice}
            <p class="flag" data-testid="call-holder-doubled"><Icon name="alert" size={14} /><span>Ce compte est présent deux fois</span></p>
          {/if}
          {#if holders.some((other, rank) => other.user !== holder.user && sameName(names[rank], names[index]))}
            <p class="flag same" data-testid="call-holder-namesake"><Icon name="alert" size={14} /><span>Un autre compte porte ce nom</span></p>
          {/if}
          {#if print !== undefined}
            <p class="print" data-testid="call-print">
              {#each print as block, place (place)}
                <span aria-hidden="true">{block}</span>
              {/each}
              <span class="sr-only">Empreinte : {spoken(print)}</span>
            </p>
          {:else}
            <p class="help">Empreinte masquée tant que le code n'est pas affiché.</p>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if holders.length > 0 && outside.length > 0}
    <p class="help" data-testid="call-holders-outside">Dans le salon, sans les clés : {listed(outside)}.</p>
  {/if}
  <p class="help">
    Cette liste vient des clés de l'appel, pas du serveur. Les noms, eux, viennent du serveur. Pour vérifier une personne,
    comparez son empreinte avec celle qu'elle lit à côté de son propre nom.
  </p>
  <p class="help">
    S'il y a ici plus de présences que de personnes attendues, ou si une empreinte diffère, ne dites rien de confidentiel et
    quittez l'appel.
  </p>
  <p class="help">
    Une empreinte vaut pour une entrée dans l'appel, pas pour un appareil : elle change quand la personne revient, et
    parfois en cours d'appel.
  </p>
</section>

<style>
  .block {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  h3 {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .help {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: 1.4;
  }
  .limit strong {
    color: var(--rcord-text-normal);
  }
  .help:empty {
    margin-top: -6px;
  }
  .guide {
    align-self: flex-start;
  }
  .code {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .digits,
  .print {
    display: grid;
    grid-template-columns: repeat(3, max-content);
    gap: 2px 12px;
    margin: 0;
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.04em;
  }
  .digits {
    flex: 1;
    font-size: var(--rcord-font-size-lg);
    font-weight: 600;
  }
  .print {
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-xs);
  }
  .holders {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .holders li {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    padding: 6px 8px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-inset);
  }
  .holders .alarm {
    border-color: var(--rcord-text-danger);
  }
  .who {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 6px;
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .who strong {
    color: var(--rcord-text-strong);
  }
  .account {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .flag {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--rcord-text-danger);
    font-size: var(--rcord-font-size-xs);
    font-weight: 600;
  }
  .flag.same {
    color: var(--rcord-text-warning);
  }
</style>
