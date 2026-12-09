<script lang="ts">
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import type { FaqEntry } from '../../../content/faq';

	let { data }: { data: Array<FaqEntry & { href: string | null }> } = $props();
</script>

<div class="faq">
	{#each data as entry (entry.id)}
		<details id="faq-{entry.id}" name="faq-{entry.audience}">
			<summary>
				<span>{entry.question}</span>
				<ChevronDown size={18} strokeWidth={1.75} aria-hidden="true" />
			</summary>
			<div class="answer">
				<p>{entry.answer}</p>
				{#if entry.href && entry.link}<a href={entry.href}>{entry.link.label}</a>{/if}
			</div>
		</details>
	{/each}
</div>

<style>
	.faq {
		border-top: 1px solid var(--rule);
	}

	details {
		border-bottom: 1px solid var(--rule);
	}

	summary {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		min-height: 56px;
		padding: 10px 2px;
		cursor: pointer;
		list-style: none;
		font-family: var(--font-display);
		font-weight: 600;
		font-size: 1.08rem;
		letter-spacing: -0.015em;
	}

	summary::-webkit-details-marker {
		display: none;
	}

	summary :global(svg) {
		flex: none;
		color: var(--ink-3);
		transition: transform 0.35s var(--ease);
	}

	details[open] summary :global(svg) {
		transform: rotate(180deg);
	}

	.answer {
		padding: 0 2px 18px;
		max-width: 70ch;
	}

	details[open] .answer {
		animation: answer-in 0.35s var(--ease);
	}

	.answer a {
		display: inline-block;
		margin-top: 8px;
	}

	@keyframes answer-in {
		from {
			opacity: 0;
			transform: translateY(-6px);
		}
	}
</style>
