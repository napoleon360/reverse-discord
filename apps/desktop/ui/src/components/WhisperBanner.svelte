<script lang="ts">
  import { displayName } from "../lib/format";
  import { app, findUser, setWhisper } from "../lib/store";
  import { WHISPER_BACK_LABEL, whisperHeadline } from "../lib/whisperView";
  import Icon from "./Icon.svelte";

  const names = $derived(
    $app.whisper.targets.map((id) => $app.memberProfiles[id]?.nick ?? displayName(findUser($app, id), id)),
  );
</script>

<div class="whisper-banner" role="status">
  <button type="button" data-testid="whisper-banner" onclick={() => void setWhisper([])}>
    <Icon name="radio" size={14} />
    <span class="headline">{whisperHeadline(names)}</span>
    <span class="back">— {WHISPER_BACK_LABEL}</span>
  </button>
</div>

<style>
  .whisper-banner {
    min-width: 0;
  }
  button {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
    width: 100%;
    padding: 6px 10px;
    border: 1px solid var(--amber);
    border-radius: var(--radius-sm);
    background: linear-gradient(135deg, rgba(139, 92, 246, 0.28) 0%, rgba(245, 158, 11, 0.2) 100%);
    color: var(--text-strong);
    font-size: 0.75rem;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
    transition: border-color var(--transition);
  }
  button:hover {
    border-color: var(--brand-end);
  }
  .headline {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .back {
    color: var(--text-muted);
    font-weight: 500;
  }
</style>
