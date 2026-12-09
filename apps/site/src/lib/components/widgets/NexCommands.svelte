<script lang="ts">
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import { onMount } from 'svelte';
	import type { WidgetData } from '#lib/server/widgets.ts';

	let { data }: { data: NonNullable<WidgetData['nexCommands']> } = $props();

	let query = $state('');
	let root = $state('');
	let access = $state('');
	let dmOnly = $state(false);
	let host = $state<HTMLElement>();

	const accesses = $derived([...new Set(data.commands.map((command) => command.access))].sort((left, right) => left.localeCompare(right, 'fr')));
	const needle = $derived(query.trim().toLowerCase().replace(/^\//, ''));
	const filtered = $derived(
		data.commands.filter(
			(command) =>
				(root === '' || command.root === root) &&
				(access === '' || command.access === access) &&
				(!dmOnly || command.dm) &&
				(needle === '' ||
					command.name.toLowerCase().includes(needle) ||
					command.description.toLowerCase().includes(needle) ||
					command.params.some((param) => param.name.toLowerCase().includes(needle)))
		)
	);
	const groups = $derived(
		data.roots.map((entry) => ({ ...entry, commands: filtered.filter((command) => command.root === entry.name) })).filter((entry) => entry.commands.length > 0)
	);

	function reveal(): void {
		const id = decodeURIComponent(window.location.hash.slice(1));
		if (!id.startsWith('cmd-')) return;
		query = '';
		root = '';
		access = '';
		dmOnly = false;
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
	<div class="filters">
		<label class="field grow">
			<span>Filtrer les commandes</span>
			<input class="input mono" type="search" bind:value={query} placeholder="/music, ban, playlist…" spellcheck="false" data-testid="nex-filter" />
		</label>
		<label class="field">
			<span>Module</span>
			<select class="select" bind:value={root}>
				<option value="">Tous les modules</option>
				{#each data.roots as entry (entry.name)}
					<option value={entry.name}>/{entry.name}</option>
				{/each}
			</select>
		</label>
		<label class="field">
			<span>Accès</span>
			<select class="select access" bind:value={access}>
				<option value="">Tous les accès</option>
				{#each accesses as entry (entry)}
					<option value={entry}>{entry}</option>
				{/each}
			</select>
		</label>
		<button type="button" class="chip" aria-pressed={dmOnly} onclick={() => (dmOnly = !dmOnly)}>Utilisables en MP</button>
	</div>
	<p class="count" aria-live="polite" data-testid="nex-count">{filtered.length} commande{filtered.length > 1 ? 's' : ''} sur {data.commands.length}</p>

	{#each groups as entry (entry.name)}
		<section class="module">
			<header>
				<p class="root">/{entry.name}</p>
				<p class="about">{entry.description}</p>
			</header>
			<div class="list">
				{#each entry.commands as command (command.id)}
					<details id={command.id}>
						<summary>
							<ChevronRight size={14} strokeWidth={1.75} aria-hidden="true" />
							<code class="name">{command.name}</code>
							<span class="desc">{command.description}</span>
							{#if command.dm}<span class="tag">MP</span>{/if}
						</summary>
						<div class="body">
							<p><span class="k">Accès</span> {command.access}</p>
							{#if command.cooldown > 0}<p><span class="k">Délai</span> {command.cooldown} s entre deux usages</p>{/if}
							{#if command.params.length > 0}
								<ul>
									{#each command.params as param (param.name)}
										<li>
											<code>{param.name}</code>
											<span class="type">{param.type}{param.required ? ', obligatoire' : ', facultatif'}</span>
											<span>{param.description}</span>
											{#if param.choices}<span class="choices">Choix : {param.choices.join(', ')}</span>{/if}
										</li>
									{/each}
								</ul>
							{:else}
								<p class="quiet">Aucun paramètre.</p>
							{/if}
						</div>
					</details>
				{/each}
			</div>
		</section>
	{:else}
		<p class="none">Aucune commande ne correspond. Effacez les filtres pour tout revoir.</p>
	{/each}
</div>

<style>
	.filters {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: 12px;
	}

	.grow {
		flex: 1 1 220px;
	}

	.access {
		max-width: 260px;
	}

	.chip {
		min-height: 42px;
	}

	.count {
		margin: 10px 0 0;
		font-family: var(--font-mono);
		font-size: 0.78rem;
		color: var(--ink-2);
	}

	.module {
		margin-top: 22px;
		border: 1px solid var(--rule);
		border-radius: var(--radius);
		background: var(--surface);
		overflow: hidden;
	}

	.module header {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 4px 14px;
		padding: 10px 14px;
		background: var(--surface-2);
		border-bottom: 1px solid var(--rule);
	}

	.root {
		font-family: var(--font-mono);
		font-weight: 700;
		font-size: 0.95rem;
		color: var(--accent);
	}

	.about {
		font-size: 0.875rem;
		color: var(--ink-2);
	}

	details + details {
		border-top: 1px solid var(--rule);
	}

	details:target {
		background: var(--accent-soft);
	}

	summary {
		display: grid;
		grid-template-columns: 14px minmax(150px, 230px) minmax(0, 1fr) auto;
		align-items: center;
		gap: 10px;
		min-height: 44px;
		padding: 6px 14px;
		cursor: pointer;
		list-style: none;
		font-size: 0.9rem;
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

	.name {
		font-weight: 600;
		font-size: 0.84rem;
		overflow-wrap: anywhere;
	}

	.desc {
		color: var(--ink-2);
		min-width: 0;
	}

	.tag {
		padding: 1px 7px;
		border: 1px solid var(--rule-strong);
		border-radius: 999px;
		font-family: var(--font-mono);
		font-size: 0.6875rem;
		color: var(--ink-2);
	}

	.body {
		padding: 4px 14px 14px 38px;
		font-size: 0.875rem;
	}

	.body p {
		margin-top: 4px;
	}

	.k {
		display: inline-block;
		min-width: 52px;
		font-family: var(--font-mono);
		font-size: 0.75rem;
		color: var(--ink-2);
	}

	ul {
		margin: 8px 0 0;
		padding: 0;
		list-style: none;
		border-top: 1px dashed var(--rule);
	}

	li {
		display: flex;
		flex-wrap: wrap;
		gap: 2px 10px;
		padding: 6px 0;
		border-bottom: 1px dashed var(--rule);
		margin: 0;
		max-width: none;
	}

	li code {
		font-weight: 600;
	}

	.type,
	.choices,
	.quiet {
		color: var(--ink-2);
		font-size: 0.8125rem;
	}

	.choices {
		flex-basis: 100%;
	}

	.none {
		margin-top: 20px;
		padding: 28px;
		border: 1px dashed var(--rule-strong);
		border-radius: var(--radius);
		text-align: center;
		color: var(--ink-2);
	}

	@media (max-width: 720px) {
		summary {
			grid-template-columns: 14px minmax(0, 1fr) auto;
		}

		.desc {
			grid-column: 2 / -1;
		}

		.body {
			padding-left: 14px;
		}
	}
</style>
