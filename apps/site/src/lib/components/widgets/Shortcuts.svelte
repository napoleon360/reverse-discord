<script lang="ts">
	import { scrollable } from '#lib/actions.ts';
	import type { Shortcut } from '../../../content/shortcuts';

	let { data }: { data: Shortcut[] } = $props();

	let query = $state('');
	let scope = $state('');

	const scopes = $derived([...new Set(data.map((entry) => entry.scope))]);
	const needle = $derived(query.trim().toLowerCase());
	const rows = $derived(
		data.filter(
			(entry) =>
				(scope === '' || entry.scope === scope) &&
				(needle === '' || entry.action.toLowerCase().includes(needle) || entry.keys.join('+').toLowerCase().includes(needle))
		)
	);
</script>

<div class="filters">
	<label class="field grow">
		<span>Filtrer les raccourcis</span>
		<input class="input" type="search" bind:value={query} placeholder="micro, palette, Ctrl…" data-testid="shortcut-filter" />
	</label>
	<div class="chips" role="group" aria-label="Domaine">
		<button type="button" class="chip" aria-pressed={scope === ''} onclick={() => (scope = '')}>Tous</button>
		{#each scopes as entry (entry)}
			<button type="button" class="chip" aria-pressed={scope === entry} onclick={() => (scope = entry)}>{entry}</button>
		{/each}
	</div>
</div>
<div class="table-wrap" use:scrollable role="region" aria-label="Raccourcis clavier">
	<table>
		<thead><tr><th scope="col">Touches</th><th scope="col">Action</th><th scope="col">Domaine</th></tr></thead>
		<tbody>
			{#each rows as entry (entry.scope + entry.keys.join('+') + entry.action)}
				<tr>
					<td class="keys">{#each entry.keys as key, index (index)}{#if index > 0}<span class="plus" aria-hidden="true">+</span>{/if}<kbd>{key}</kbd>{/each}</td>
					<td>{entry.action}</td>
					<td class="scope">{entry.scope}</td>
				</tr>
			{:else}
				<tr><td colspan="3" class="none">Aucun raccourci ne correspond.</td></tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.filters {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: 12px;
		margin-bottom: 12px;
	}

	.grow {
		flex: 1 1 220px;
	}

	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}

	.keys {
		white-space: nowrap;
	}

	kbd {
		display: inline-block;
		min-width: 26px;
		padding: 2px 7px;
		border: 1px solid var(--rule-strong);
		border-bottom-width: 2px;
		border-radius: 5px;
		background: var(--surface-2);
		font-size: 0.78rem;
		text-align: center;
	}

	.plus {
		margin: 0 4px;
		color: var(--ink-3);
	}

	.scope {
		font-family: var(--font-mono);
		font-size: 0.75rem;
		color: var(--ink-2);
		white-space: nowrap;
	}

	.none {
		padding: 24px;
		text-align: center;
		color: var(--ink-2);
	}
</style>
