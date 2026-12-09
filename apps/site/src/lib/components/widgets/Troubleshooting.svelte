<script lang="ts">
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import { onMount } from 'svelte';
	import type { Trouble } from '../../../content/troubleshooting';

	let { data }: { data: { areas: string[]; items: Array<Trouble & { href: string | null }> } } = $props();

	let query = $state('');
	let area = $state('');
	let host = $state<HTMLElement>();

	function fold(value: string): string {
		return value
			.normalize('NFD')
			.replace(/[̀-ͯ]/g, '')
			.toLowerCase();
	}

	const tokens = $derived(fold(query).split(/\s+/).filter(Boolean));
	const rows = $derived(
		data.items.filter((entry) => {
			if (area !== '' && entry.area !== area) return false;
			const text = fold(`${entry.symptom} ${entry.cause} ${entry.fix}`);
			return tokens.every((token) => text.includes(token));
		})
	);

	function reveal(): void {
		const id = decodeURIComponent(window.location.hash.slice(1));
		if (!id.startsWith('panne-')) return;
		query = '';
		area = '';
		queueMicrotask(() => {
			const target = host?.querySelector<HTMLDetailsElement>(`#${CSS.escape(id)}`);
			if (!target) return;
			target.open = true;
			target.scrollIntoView({ block: 'center' });
		});
	}

	onMount(() => {
		reveal();
		window.addEventListener('hashchange', reveal);
		return () => window.removeEventListener('hashchange', reveal);
	});
</script>

<div bind:this={host}>
	<label class="field">
		<span>Décrivez le symptôme</span>
		<input class="input" type="search" bind:value={query} placeholder="403, pas de son, passkeys, SmartScreen…" data-testid="trouble-filter" />
	</label>
	<div class="chips" role="group" aria-label="Domaine">
		<button type="button" class="chip" aria-pressed={area === ''} onclick={() => (area = '')}>Tout</button>
		{#each data.areas as entry (entry)}
			<button type="button" class="chip" aria-pressed={area === entry} onclick={() => (area = entry)}>{entry}</button>
		{/each}
	</div>
	<p class="count" aria-live="polite" data-testid="trouble-count">{rows.length} fiche{rows.length > 1 ? 's' : ''} sur {data.items.length}</p>
	<div class="list">
		{#each rows as entry (entry.id)}
			<details id="panne-{entry.id}">
				<summary>
					<ChevronRight size={14} strokeWidth={1.75} aria-hidden="true" />
					<span class="symptom">{entry.symptom}</span>
					<span class="area">{entry.area}</span>
				</summary>
				<dl>
					<dt>Cause probable</dt>
					<dd>{entry.cause}</dd>
					<dt>Remède</dt>
					<dd>{entry.fix}</dd>
				</dl>
				{#if entry.href && entry.link}<a class="more" href={entry.href}>{entry.link.label}</a>{/if}
			</details>
		{:else}
			<p class="none">Aucune fiche ne correspond. Essayez un autre mot, ou lisez les journaux ci-dessous.</p>
		{/each}
	</div>
</div>

<style>
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin-top: 12px;
	}

	.count {
		margin-top: 12px;
		font-family: var(--font-mono);
		font-size: 0.78rem;
		color: var(--ink-2);
	}

	.list {
		margin-top: 10px;
		border: 1px solid var(--rule);
		border-radius: var(--radius);
		background: var(--surface);
		overflow: hidden;
	}

	details + details {
		border-top: 1px solid var(--rule);
	}

	details:target {
		background: var(--accent-soft);
	}

	summary {
		display: grid;
		grid-template-columns: 14px minmax(0, 1fr) auto;
		align-items: center;
		gap: 10px;
		min-height: 48px;
		padding: 8px 14px;
		cursor: pointer;
		list-style: none;
	}

	summary::-webkit-details-marker {
		display: none;
	}

	summary :global(svg) {
		color: var(--ink-3);
		transition: transform 0.3s var(--ease);
	}

	details[open] summary :global(svg) {
		transform: rotate(90deg);
	}

	.symptom {
		font-weight: 600;
		font-size: 0.95rem;
	}

	.area {
		font-family: var(--font-mono);
		font-size: 0.72rem;
		color: var(--ink-2);
		white-space: nowrap;
	}

	dl {
		margin: 0;
		padding: 0 14px 6px 38px;
		font-size: 0.92rem;
	}

	dt {
		font-family: var(--font-mono);
		font-size: 0.72rem;
		color: var(--ink-2);
		margin-top: 6px;
	}

	dd {
		margin: 2px 0 0;
		max-width: 72ch;
	}

	.more {
		display: inline-block;
		margin: 6px 14px 14px 38px;
		font-size: 0.9rem;
	}

	.none {
		padding: 28px;
		text-align: center;
		color: var(--ink-2);
	}

	@media (max-width: 720px) {
		.area {
			display: none;
		}

		summary {
			grid-template-columns: 14px minmax(0, 1fr);
		}

		dl,
		.more {
			padding-left: 14px;
			margin-left: 0;
		}

		.more {
			margin-left: 14px;
		}
	}
</style>
