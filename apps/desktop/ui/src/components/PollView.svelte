<script lang="ts">
  import type { Poll } from "../lib/api";
  import { pollShare } from "../lib/pollMath";
  import Icon from "./Icon.svelte";

  type Props = {
    messageId: string;
    poll: Poll;
    canVote: boolean;
    onvote: (answerIds: number[]) => Promise<boolean>;
  };

  let { messageId, poll, canVote, onvote }: Props = $props();

  let busy = $state(false);
  let picked = $state<number[] | null>(null);

  const mine = $derived(poll.answers.filter((answer) => answer.me_voted).map((answer) => answer.answer_id));
  const selection = $derived(picked ?? mine);
  const voted = $derived(mine.length > 0);
  const changed = $derived(
    picked !== null &&
      (picked.length !== mine.length || picked.some((answerId) => !mine.includes(answerId))),
  );
  const group = $derived(`poll-${messageId}`);

  function choose(answerId: number, checked: boolean): void {
    if (poll.allow_multiselect) {
      const current = selection.filter((entry) => entry !== answerId);
      picked = checked ? [...current, answerId].sort((left, right) => left - right) : current;
    } else {
      picked = checked ? [answerId] : [];
    }
  }

  async function send(answerIds: number[]): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    const accepted = await onvote(answerIds);
    busy = false;
    if (accepted) {
      picked = null;
    }
  }

  function voters(count: number): string {
    return count > 1 ? `${count} votants` : `${count} votant`;
  }
</script>

<section class="poll" aria-label={`Sondage : ${poll.question}`} data-testid="poll">
  <header>
    <span class="mark" aria-hidden="true"><Icon name="poll" size={16} /></span>
    <p class="question">{poll.question}</p>
  </header>
  <p class="hint">{poll.allow_multiselect ? "Plusieurs réponses possibles" : "Une seule réponse"}</p>
  <fieldset disabled={!canVote || busy}>
    <legend class="sr-only">{poll.question}</legend>
    {#each poll.answers as answer (answer.answer_id)}
      {@const share = pollShare(answer.votes, poll.voters)}
      <label class="answer" class:mine={answer.me_voted}>
        <span class="fill" style:width={`${share}%`} aria-hidden="true"></span>
        <input
          type={poll.allow_multiselect ? "checkbox" : "radio"}
          name={group}
          value={answer.answer_id}
          checked={selection.includes(answer.answer_id)}
          onchange={(event) => choose(answer.answer_id, event.currentTarget.checked)}
        />
        <span class="label">{answer.text}</span>
        <span class="share" data-testid="poll-share">
          {share} %<span class="sr-only">, {answer.votes} voix</span>
        </span>
      </label>
    {/each}
  </fieldset>
  <footer>
    <span class="count" data-testid="poll-voters">{voters(poll.voters)}</span>
    {#if canVote}
      {#if voted}
        <button type="button" class="button-quiet" disabled={busy} onclick={() => void send([])}>
          Retirer mon vote
        </button>
      {/if}
      <button
        type="button"
        class="button-primary"
        disabled={busy || !changed || selection.length === 0}
        onclick={() => void send(selection)}
      >
        {voted ? "Changer de vote" : "Voter"}
      </button>
    {/if}
  </footer>
</section>

<style>
  .poll {
    display: grid;
    gap: 8px;
    max-width: 440px;
    margin-top: 6px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background: var(--surface-inset);
  }

  header {
    display: flex;
    gap: 8px;
    align-items: flex-start;
  }

  .mark {
    display: inline-flex;
    color: var(--text-accent);
  }

  .question {
    margin: 0;
    font-weight: 600;
    color: var(--text-strong);
    overflow-wrap: anywhere;
  }

  .hint {
    margin: 0;
    font-size: 0.8rem;
    color: var(--text-muted);
  }

  fieldset {
    display: grid;
    gap: 6px;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .answer {
    position: relative;
    display: flex;
    gap: 8px;
    align-items: center;
    min-height: 36px;
    padding: 6px 10px;
    overflow: hidden;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background: var(--bg-secondary);
    cursor: pointer;
  }

  .answer.mine {
    border-color: var(--accent);
  }

  .answer:focus-within {
    box-shadow: var(--focus-ring);
  }

  fieldset:disabled .answer {
    cursor: default;
  }

  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    background: var(--bg-accent-soft);
    transition: width var(--duration) var(--ease);
  }

  input,
  .label,
  .share {
    position: relative;
  }

  .label {
    flex: 1;
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }

  .share {
    font-variant-numeric: tabular-nums;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  footer {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }

  .count {
    flex: 1;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  @media (prefers-reduced-motion: reduce) {
    .fill {
      transition: none;
    }
  }
</style>
