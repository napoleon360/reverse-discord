<script lang="ts">
	import { scrollable } from '#lib/actions.ts';
	import type { WidgetData } from '#lib/server/widgets.ts';

	let { data }: { data: NonNullable<WidgetData['envReference']> } = $props();

	let query = $state('');
	let group = $state('');
	let secretsOnly = $state(false);

	const needle = $derived(query.trim().toLowerCase());
	const rows = $derived(
		data.vars.filter(
			(entry) =>
				(group === '' || entry.group === group) &&
				(!secretsOnly || entry.secret) &&
				(needle === '' || entry.name.toLowerCase().includes(needle) || entry.rule.toLowerCase().includes(needle) || entry.service.includes(needle))
		)
	);
</script>

<div class="filters">
	<label class="field grow">
		<span>Filtrer les variables</span>
		<input class="input mono" type="search" bind:value={query} placeholder="RCORD_SMTP_HOST, secret, proxy…" spellcheck="false" data-testid="env-filter" />
	</label>
	<label class="field">
		<span>Groupe</span>
		<select class="select" bind:value={group}>
			<option value="">Tous les groupes</option>
			{#each data.groups as entry (entry.id)}
				<option value={entry.id}>{entry.label}</option>
			{/each}
		</select>
	</label>
	<button type="button" class="chip" aria-pressed={secretsOnly} onclick={() => (secretsOnly = !secretsOnly)}>Secrets seulement</button>
</div>
<p class="count" aria-live="polite">{rows.length} variable{rows.length > 1 ? 's' : ''} sur {data.vars.length}</p>
<div class="table-wrap" use:scrollable role="region" aria-label="Référence des variables">
	<table class="vars">
		<thead>
			<tr><th scope="col">Variable</th><th scope="col">Lue par</th><th scope="col">Défaut</th><th scope="col">Règle</th></tr>
		</thead>
		<tbody>
			{#each rows as entry (entry.name)}
				<tr id="var-{entry.name}">
					<td>
						<code>{entry.name}</code>{#if entry.secret}<span class="badge-secret">secret</span>{/if}
					</td>
					<td class="service">{entry.service}</td>
					<td>{@html entry.fallback}</td>
					<td>
						{@html entry.rule}
						{#if entry.guide}<a class="more" href={entry.guide}>Guide</a>{/if}
					</td>
				</tr>
			{:else}
				<tr><td colspan="4" class="none">Aucune variable ne correspond. Effacez le filtre pour tout revoir.</td></tr>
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
	}

	.grow {
		flex: 1 1 240px;
	}

	.chip {
		min-height: 42px;
	}

	.count {
		margin-top: 10px;
		font-family: var(--font-mono);
		font-size: 0.78rem;
		color: var(--ink-2);
	}

	.table-wrap {
		margin-top: 10px;
	}

	.service {
		font-family: var(--font-mono);
		font-size: 0.78rem;
		color: var(--ink-2);
		white-space: nowrap;
	}

	.more {
		margin-left: 6px;
		white-space: nowrap;
		font-size: 0.85rem;
	}

	.none {
		padding: 24px;
		text-align: center;
		color: var(--ink-2);
	}

	tr:target {
		background: var(--accent-soft);
	}

	td :global(code) {
		padding: 0.1em 0.3em;
		border: 1px solid var(--rule);
		border-radius: 4px;
		background: var(--surface-2);
		overflow-wrap: anywhere;
	}
</style>
