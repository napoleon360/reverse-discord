<script lang="ts">
  import { shortAuthenticator } from "../lib/voiceMlsDriver";
  import { sealState } from "../lib/sealView";
  import { app } from "../lib/store";
  import { mlsPhaseLabel, mlsView } from "../lib/voiceMlsStatus";

  const view = $derived($mlsView);
  const code = $derived(shortAuthenticator(view.authenticator));
  const joined = $derived(view.epoch !== null);
  const others = $derived(
    Object.entries($app.voiceStates).filter(
      ([userId, presence]) => presence.channelId === view.channelId && presence.bot !== true && userId !== $app.user?.id,
    ).length,
  );
  const counts = $derived($sealState?.counts ?? null);
</script>

<section
  class="mls"
  data-rcord-protected="voice-mls"
  aria-label="Groupe MLS du salon vocal"
  data-testid="voice-mls"
  data-phase={view.phase}
  data-epoch={view.epoch ?? ""}
  data-authenticator={view.authenticator ?? ""}
>
  <p class="head">
    <span class="key">Groupe MLS</span>
    <strong data-testid="voice-mls-phase">{mlsPhaseLabel(view, others)}</strong>
    <span class="tag">Mode développeur</span>
  </p>
  <dl class="grid">
    <div>
      <dt>Époque</dt>
      <dd data-testid="voice-mls-epoch">{joined ? view.epoch : "—"}</dd>
    </div>
    <div>
      <dt>Membres du groupe</dt>
      <dd data-testid="voice-mls-members">{joined ? view.members.length : "—"}</dd>
    </div>
    <div class="wide">
      <dt>Authentificateur</dt>
      <dd class="code" data-testid="voice-mls-authenticator">{code ?? "—"}</dd>
    </div>
  </dl>
  {#if view.detail !== null}
    <p class="ui-alert warning" data-testid="voice-mls-detail">{view.detail}</p>
  {/if}
  {#if $app.voice.encrypted}
    {#if counts !== null}
      <p class="hint" data-testid="voice-mls-counts">
        Trames envoyées chiffrées : {counts.sealed} · retenues : {counts.held} · reçues déchiffrées : {counts.opened} · reçues
        en clair et jetées : {counts.clear}
      </p>
    {/if}
    <p class="hint">Les clés de ce groupe chiffrent le son et l'image de cet appel.</p>
  {:else}
    <p class="hint">Accord de clés seulement : cet appel n'est pas chiffré par ce groupe.</p>
  {/if}
</section>

<style>
  .mls {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding-top: 8px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px;
    margin: 0;
    min-width: 0;
  }
  .key,
  dt {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
  strong {
    color: var(--rcord-text-strong);
  }
  .tag {
    margin-left: auto;
    padding: 0 6px;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: 700;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 10px;
    margin: 0;
  }
  .grid div {
    min-width: 0;
  }
  .wide {
    grid-column: 1 / -1;
  }
  dd {
    margin: 0;
    overflow: hidden;
    color: var(--rcord-text-normal);
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .code {
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-xs);
  }
  .hint {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
  }
</style>
