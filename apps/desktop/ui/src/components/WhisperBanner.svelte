<script lang="ts">
  import { displayName } from "../lib/format";
  import { app, findUser } from "../lib/store";
  import { setWhisper } from "../lib/lateActions";
  import { WHISPER_BACK_LABEL, whisperHeadline } from "../lib/whisperView";
  import Icon from "./Icon.svelte";

  const names = $derived(
    $app.whisper.targets.map((id) => $app.memberProfiles[id]?.nick ?? displayName(findUser($app, id), id)),
  );
  const headline = $derived(whisperHeadline(names));
</script>

<div class="whisper" role="status">
  <button
    type="button"
    class="whisper-banner"
    title={`${headline} — ${WHISPER_BACK_LABEL}`}
    data-testid="whisper-banner"
    onclick={() => void setWhisper([])}
  >
    <Icon name="radio" size={12} />
    <span class="headline">{headline}</span>
    <span class="sr-only">— {WHISPER_BACK_LABEL}</span>
  </button>
</div>

<style>
  .whisper {
    min-width: 0;
  }
  .whisper-banner {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 100%;
    min-width: 0;
    height: 16px;
    min-height: 0;
    padding: 0;
    border: 0;
    background-color: transparent;
    color: var(--rcord-text-warning);
    font-size: 0.75rem;
    font-weight: 600;
    line-height: 16px;
    text-align: left;
    cursor: pointer;
  }
  .whisper-banner:hover .headline {
    text-decoration: underline;
  }
  .headline {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  @media (max-width: 767px) {
    .whisper-banner {
      height: 22px;
      line-height: 22px;
    }
  }
</style>
