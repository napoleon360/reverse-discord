<script lang="ts">
	import CornerDownLeft from '@lucide/svelte/icons/corner-down-left';
	import Search from '@lucide/svelte/icons/search';
	import { goto } from '$app/navigation';
	import { link } from '#lib/paths.ts';
	import { site } from '#lib/site.svelte.ts';

	type Entry = { kind: string; title: string; detail: string; href: string; keywords: string };
	type Prepared = Entry & { t: string; d: string; k: string };
	type Hit = { entry: Prepared; score: number };
	type Group = { kind: string; label: string; hits: Hit[] };

	const KINDS: Array<{ kind: string; label: string }> = [
		{ kind: 'page', label: 'Pages' },
		{ kind: 'fournisseur', label: 'Fournisseurs OAuth' },
		{ kind: 'variable', label: 'Variables' },
		{ kind: 'commande', label: 'Commandes Nex' },
		{ kind: 'section', label: 'Sections' },
		{ kind: 'code', label: 'Codes d’erreur' }
	];
	const SUGGESTIONS = ['Spotify', 'Nex', 'SMTP', 'Stockfish', 'passkeys', 'TURN'];

	let dialog = $state<HTMLDialogElement>();
	let input = $state<HTMLInputElement>();
	let query = $state('');
	let entries = $state<Prepared[]>([]);
	let status = $state<'idle' | 'loading' | 'ready' | 'error'>('idle');
	let cursor = $state(0);
	let closing = $state(false);

	function fold(value: string): string {
		return value
			.normalize('NFD')
			.replace(/[̀-ͯ]/g, '')
			.toLowerCase();
	}

	async function load(): Promise<void> {
		if (status === 'ready' || status === 'loading') return;
		status = 'loading';
		try {
			const response = await fetch(link('/search.json'));
			if (!response.ok) throw new Error(String(response.status));
			const raw = (await response.json()) as Entry[];
			entries = raw.map((entry) => ({ ...entry, t: fold(entry.title), d: fold(entry.detail), k: fold(entry.keywords) }));
			status = 'ready';
		} catch {
			status = 'error';
		}
	}

	const tokens = $derived(fold(query).split(/\s+/).filter(Boolean));

	const groups = $derived.by<Group[]>(() => {
		if (tokens.length === 0 || entries.length === 0) return [];
		const hits: Hit[] = [];
		for (const entry of entries) {
			let score = 0;
			let matched = true;
			for (const token of tokens) {
				let best = 0;
				if (entry.t === token) best = 120;
				else if (entry.t.startsWith(token)) best = 70;
				else if (entry.t.includes(token)) best = 45;
				else if (entry.d.includes(token)) best = 14;
				else if (entry.k.includes(token)) best = 5;
				if (best === 0) {
					matched = false;
					break;
				}
				score += best;
			}
			if (matched) hits.push({ entry, score: score - entry.t.length / 200 });
		}
		hits.sort((left, right) => right.score - left.score);
		return KINDS.map(({ kind, label }) => ({ kind, label, hits: hits.filter((hit) => hit.entry.kind === kind).slice(0, 6) })).filter(
			(group) => group.hits.length > 0
		);
	});

	const flat = $derived(groups.flatMap((group) => group.hits));

	function parts(text: string): Array<{ text: string; hit: boolean }> {
		if (tokens.length === 0) return [{ text, hit: false }];
		const folded = fold(text);
		if (folded.length !== text.length) return [{ text, hit: false }];
		const marks = new Array<boolean>(text.length).fill(false);
		for (const token of tokens) {
			let from = folded.indexOf(token);
			while (from !== -1) {
				for (let index = from; index < from + token.length; index += 1) marks[index] = true;
				from = folded.indexOf(token, from + token.length);
			}
		}
		const out: Array<{ text: string; hit: boolean }> = [];
		for (let index = 0; index < text.length; index += 1) {
			const hit = marks[index] === true;
			const last = out[out.length - 1];
			if (last && last.hit === hit) last.text += text[index];
			else out.push({ text: text[index] ?? '', hit });
		}
		return out;
	}

	function close(): void {
		if (!dialog?.open || closing) return;
		closing = true;
		window.setTimeout(() => {
			closing = false;
			dialog?.close();
		}, 130);
	}

	function open(hit: Hit | undefined): void {
		if (!hit) return;
		dialog?.close();
		void goto(hit.entry.href);
	}

	function keys(event: KeyboardEvent): void {
		if (event.key === 'ArrowDown') {
			event.preventDefault();
			cursor = flat.length === 0 ? 0 : (cursor + 1) % flat.length;
		} else if (event.key === 'ArrowUp') {
			event.preventDefault();
			cursor = flat.length === 0 ? 0 : (cursor - 1 + flat.length) % flat.length;
		} else if (event.key === 'Enter') {
			event.preventDefault();
			open(flat[cursor]);
		} else if (event.key === 'Escape') {
			event.preventDefault();
			close();
		}
	}

	$effect(() => {
		void query;
		cursor = 0;
	});

	$effect(() => {
		if (!dialog) return;
		if (site.paletteOpen && !dialog.open) {
			dialog.showModal();
			void load();
			queueMicrotask(() => input?.select());
		} else if (!site.paletteOpen && dialog.open) {
			close();
		}
	});

	$effect(() => {
		const index = cursor;
		const node = dialog?.querySelector<HTMLElement>(`[data-index="${index}"]`);
		node?.scrollIntoView({ block: 'nearest' });
	});
</script>

<dialog
	bind:this={dialog}
	class:closing
	aria-label="Recherche dans le site"
	onclose={() => (site.paletteOpen = false)}
	oncancel={(event) => {
		event.preventDefault();
		close();
	}}
	onclick={(event) => {
		if (event.target === dialog) close();
	}}
	data-testid="palette"
>
	<div class="panel">
		<div class="query">
			<Search size={18} strokeWidth={1.75} aria-hidden="true" />
			<input
				bind:this={input}
				bind:value={query}
				onkeydown={keys}
				type="text"
				role="combobox"
				aria-expanded={flat.length > 0}
				aria-controls="palette-results"
				aria-activedescendant={flat.length > 0 ? `palette-option-${cursor}` : undefined}
				aria-label="Rechercher une page, une variable, une commande"
				placeholder="Page, variable RCORD_*, commande Nex, code d’erreur…"
				autocomplete="off"
				spellcheck="false"
				data-testid="palette-input"
			/>
			<button class="esc" type="button" onclick={close} aria-label="Échap : fermer la recherche"><kbd>Échap</kbd></button>
		</div>
		<div class="results" id="palette-results" role="listbox" aria-label="Résultats">
			{#if status === 'error'}
				<p class="empty">L’index de recherche n’a pas pu être chargé. Rechargez la page.</p>
			{:else if tokens.length === 0}
				<div class="hints">
					<p>Essayez :</p>
					{#each SUGGESTIONS as suggestion (suggestion)}
						<button type="button" class="chip" onclick={() => (query = suggestion)}>{suggestion}</button>
					{/each}
				</div>
			{:else if status === 'loading'}
				<p class="empty">Chargement de l’index…</p>
			{:else if flat.length === 0}
				<p class="empty">Aucun résultat pour « {query} ». Essayez un nom de variable, de commande ou de fournisseur.</p>
			{:else}
				{#each groups as group (group.kind)}
					<p class="group" role="presentation">{group.label}</p>
					{#each group.hits as hit (hit.entry.href + hit.entry.title)}
						{@const index = flat.indexOf(hit)}
						<a
							href={hit.entry.href}
							id="palette-option-{index}"
							role="option"
							aria-selected={index === cursor}
							data-index={index}
							data-kind={hit.entry.kind}
							tabindex="-1"
							onclick={(event) => {
								event.preventDefault();
								open(hit);
							}}
							onpointermove={() => (cursor = index)}
						>
							<span class="title" class:mono={hit.entry.kind === 'variable' || hit.entry.kind === 'commande'}>
								{#each parts(hit.entry.title) as part, position (position)}{#if part.hit}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}
							</span>
							<span class="detail">{hit.entry.detail}</span>
							<span class="enter" aria-hidden="true"><CornerDownLeft size={14} strokeWidth={1.75} /></span>
						</a>
					{/each}
				{/each}
			{/if}
		</div>
		<p class="foot" aria-hidden="true"><kbd>↑</kbd><kbd>↓</kbd> naviguer <kbd>Entrée</kbd> ouvrir <kbd>Échap</kbd> fermer</p>
	</div>
</dialog>

<style>
	dialog {
		width: min(680px, calc(100vw - 24px));
		max-height: min(620px, calc(100vh - 96px));
		margin: 72px auto 0;
		padding: 0;
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius-lg);
		background: var(--surface);
		color: var(--ink);
		box-shadow: var(--shadow);
		overflow: hidden;
	}

	dialog[open] {
		display: flex;
		animation: palette-in 0.34s var(--spring);
	}

	dialog.closing {
		animation: palette-out 0.13s ease-in forwards;
	}

	dialog::backdrop {
		background: rgba(8, 10, 14, 0.55);
		animation: backdrop-in 0.2s ease;
	}

	@keyframes palette-in {
		from {
			opacity: 0;
			transform: translateY(-10px) scale(0.965);
		}
		to {
			opacity: 1;
			transform: none;
		}
	}

	@keyframes palette-out {
		to {
			opacity: 0;
			transform: translateY(-6px) scale(0.98);
		}
	}

	@keyframes backdrop-in {
		from {
			opacity: 0;
		}
	}

	.panel {
		display: flex;
		flex-direction: column;
		width: 100%;
		min-height: 0;
	}

	.query {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 0 14px;
		border-bottom: 1px solid var(--rule);
		color: var(--ink-2);
	}

	input {
		flex: 1;
		min-width: 0;
		height: 54px;
		border: 0;
		outline: 0;
		background: transparent;
		color: var(--ink);
		font: inherit;
		font-size: 1rem;
	}

	input::placeholder {
		color: var(--ink-3);
	}

	.esc {
		border: 0;
		background: transparent;
		padding: 6px;
		cursor: pointer;
	}

	kbd {
		padding: 1px 6px;
		border: 1px solid var(--rule);
		border-radius: 4px;
		background: var(--surface-2);
		font-size: 0.6875rem;
		color: var(--ink-2);
	}

	.results {
		overflow-y: auto;
		padding: 6px;
		min-height: 120px;
	}

	.group {
		padding: 10px 10px 4px;
		font-family: var(--font-mono);
		font-size: 0.7rem;
		color: var(--ink-2);
	}

	a {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		column-gap: 12px;
		padding: 8px 10px;
		border-radius: var(--radius);
		color: var(--ink);
		text-decoration: none;
	}

	a[aria-selected='true'] {
		background: var(--accent-soft);
	}

	.title {
		font-weight: 560;
		font-size: 0.9375rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.title.mono {
		font-size: 0.84rem;
	}

	.detail {
		grid-column: 1;
		color: var(--ink-2);
		font-size: 0.8125rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.enter {
		grid-column: 2;
		grid-row: 1 / span 2;
		align-self: center;
		color: var(--ink-2);
		opacity: 0;
	}

	a[aria-selected='true'] .enter {
		opacity: 1;
	}

	mark {
		background: transparent;
		color: var(--accent);
		font-weight: 700;
		text-decoration: underline;
		text-decoration-thickness: 2px;
		text-underline-offset: 3px;
	}

	.empty {
		padding: 28px 14px;
		color: var(--ink-2);
		text-align: center;
	}

	.hints {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		padding: 18px 10px;
		color: var(--ink-2);
		font-size: 0.875rem;
	}

	.foot {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 8px 14px;
		border-top: 1px solid var(--rule);
		background: var(--surface-2);
		color: var(--ink-2);
		font-size: 0.75rem;
	}

	.foot kbd:nth-of-type(3),
	.foot kbd:nth-of-type(4) {
		margin-left: 10px;
	}

	@media (max-width: 560px) {
		dialog {
			margin-top: 12px;
			max-height: calc(100vh - 24px);
		}

		.foot {
			display: none;
		}

		a {
			min-height: 48px;
		}
	}
</style>
