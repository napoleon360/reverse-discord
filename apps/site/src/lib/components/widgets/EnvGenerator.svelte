<script lang="ts">
	import Check from '@lucide/svelte/icons/check';
	import Copy from '@lucide/svelte/icons/copy';
	import Download from '@lucide/svelte/icons/download';
	import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
	import { onMount } from 'svelte';
	import { scrollable } from '#lib/actions.ts';
	import { MODULES, PROFILES, SECRET_KEYS, buildEnv, drawSecrets, renderEnv, type ModuleId, type Profile, type Secrets } from '#lib/envgen.ts';
	import { site } from '#lib/site.svelte.ts';

	const placeholder: Secrets = Object.fromEntries(SECRET_KEYS.map((key) => [key, '<tiré dans votre navigateur>']));

	let profile = $state<Profile>('pi');
	let enabled = $state<ModuleId[]>(PROFILES.find((entry) => entry.id === 'pi')?.modules ?? []);
	let secrets = $state<Secrets>(placeholder);
	let copied = $state(false);

	const lines = $derived(buildEnv(profile, new Set(enabled), site.domain, secrets));
	const text = $derived(renderEnv(lines));
	const toFill = $derived(lines.filter((line) => line.kind === 'pair' && line.fill && line.value === '').length);
	const about = $derived(PROFILES.find((entry) => entry.id === profile)?.about ?? '');

	onMount(() => {
		secrets = drawSecrets();
	});

	function choose(next: Profile): void {
		profile = next;
		enabled = [...(PROFILES.find((entry) => entry.id === next)?.modules ?? [])];
	}

	function toggle(id: ModuleId): void {
		enabled = enabled.includes(id) ? enabled.filter((entry) => entry !== id) : [...enabled, id];
	}

	async function copy(): Promise<void> {
		try {
			await navigator.clipboard.writeText(text);
			copied = true;
			window.setTimeout(() => (copied = false), 1600);
		} catch {
			copied = false;
		}
	}

	function download(): void {
		const blob = new Blob([text], { type: 'text/plain;charset=utf-8' });
		const url = URL.createObjectURL(blob);
		const anchor = document.createElement('a');
		anchor.href = url;
		anchor.download = 'rcord.env';
		document.body.appendChild(anchor);
		anchor.click();
		anchor.remove();
		window.setTimeout(() => URL.revokeObjectURL(url), 1000);
	}
</script>

<div class="gen" data-testid="env-generator">
	<div class="side">
		<div class="tabs" role="radiogroup" aria-label="Profil">
			{#each PROFILES as entry (entry.id)}
				<button
					type="button"
					role="radio"
					aria-checked={profile === entry.id}
					data-active={profile === entry.id}
					data-testid="profile-{entry.id}"
					onclick={() => choose(entry.id)}>{entry.label}</button
				>
			{/each}
		</div>
		<p class="about">{about}</p>
		<fieldset>
			<legend>Modules</legend>
			{#each MODULES as entry (entry.id)}
				<label class="module">
					<input type="checkbox" checked={enabled.includes(entry.id)} onchange={() => toggle(entry.id)} data-testid="module-{entry.id}" />
					<span class="box" aria-hidden="true"><Check size={13} strokeWidth={2.5} /></span>
					<span class="text"><span class="label">{entry.label}</span><span class="hint">{entry.hint}</span></span>
				</label>
			{/each}
		</fieldset>
	</div>
	<div class="out">
		<div class="head">
			<span class="file">rcord.env</span>
			<span class="state" aria-live="polite">
				{#if toFill > 0}{toFill} valeur{toFill > 1 ? 's' : ''} à remplir{:else}Prêt à installer{/if}
			</span>
			<button type="button" class="act" onclick={() => (secrets = drawSecrets())} aria-label="Tirer de nouveaux secrets">
				<RotateCcw size={15} strokeWidth={1.75} aria-hidden="true" />
			</button>
			<button type="button" class="act wide" class:copied onclick={copy} data-testid="env-copy">
				{#if copied}<Check size={15} strokeWidth={2} aria-hidden="true" />Copié{:else}<Copy size={15} strokeWidth={1.75} aria-hidden="true" />Copier{/if}
			</button>
			<button type="button" class="act wide" onclick={download} data-testid="env-download">
				<Download size={15} strokeWidth={1.75} aria-hidden="true" />Télécharger
			</button>
		</div>
		<pre use:scrollable role="region" aria-label="Fichier rcord.env généré" data-testid="env-output">{#each lines as line, index (index)}{#if line.kind === 'title'}{index === 0 ? '' : '\n'}<span class="c"># {line.text}</span>{'\n'}{:else if line.kind === 'note'}<span class="c"># {line.text}</span>{'\n'}{:else}<span class="k">{line.key}</span>=<span class:s={line.secret} class:f={line.fill && line.value === ''}>{line.value}</span>{'\n'}{/if}{/each}</pre>
	</div>
</div>

<style>
	.gen {
		display: grid;
		grid-template-columns: minmax(250px, 320px) minmax(0, 1fr);
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius-lg);
		background: var(--surface);
		overflow: hidden;
	}

	.side {
		padding: 16px;
		border-right: 1px solid var(--rule);
	}

	.tabs {
		position: relative;
		display: grid;
		gap: 2px;
		padding: 3px;
		border: 1px solid var(--rule);
		border-radius: var(--radius);
		background: var(--surface-2);
	}

	.tabs button {
		position: relative;
		z-index: 1;
		min-height: 36px;
		padding: 0 10px;
		border: 0;
		border-radius: 4px;
		background: transparent;
		color: var(--ink-2);
		font-size: 0.875rem;
		font-weight: 560;
		text-align: left;
		cursor: pointer;
	}

	.tabs button[aria-checked='true'] {
		color: var(--ink);
		background: var(--surface);
		box-shadow: 0 0 0 1px var(--rule-strong);
	}

	.about {
		margin-top: 10px;
		color: var(--ink-2);
		font-size: 0.85rem;
		max-width: none;
	}

	fieldset {
		margin: 16px 0 0;
		padding: 0;
		border: 0;
	}

	legend {
		padding: 0;
		font-family: var(--font-mono);
		font-size: 0.75rem;
		color: var(--ink-2);
		margin-bottom: 6px;
	}

	.module {
		position: relative;
		display: flex;
		gap: 10px;
		padding: 7px 4px;
		border-top: 1px solid var(--rule);
		cursor: pointer;
	}

	.module input {
		position: absolute;
		opacity: 0;
		width: 18px;
		height: 18px;
		margin: 2px 0 0;
	}

	.box {
		flex: none;
		display: grid;
		place-items: center;
		width: 18px;
		height: 18px;
		margin-top: 2px;
		border: 1px solid var(--ink-3);
		border-radius: 4px;
		color: transparent;
		transition:
			background-color 0.2s ease,
			border-color 0.2s ease;
	}

	.box :global(svg) {
		transform: scale(0.3);
		transition: transform 0.3s var(--spring);
	}

	.module input:checked + .box {
		background: var(--accent-fill);
		border-color: var(--accent-fill);
		color: var(--on-accent);
	}

	.module input:checked + .box :global(svg) {
		transform: none;
	}

	.module input:focus-visible + .box {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	.text {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.label {
		font-size: 0.9rem;
		font-weight: 560;
	}

	.hint {
		font-size: 0.78rem;
		color: var(--ink-2);
		line-height: 1.4;
	}

	.out {
		display: flex;
		flex-direction: column;
		min-width: 0;
		background: var(--code-bg);
	}

	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		min-height: 46px;
		padding: 6px 8px 6px 14px;
		border-bottom: 1px solid var(--rule);
		background: var(--surface-2);
	}

	.file {
		font-family: var(--font-mono);
		font-size: 0.8rem;
		font-weight: 600;
	}

	.state {
		margin-right: auto;
		padding-left: 8px;
		font-size: 0.78rem;
		color: var(--ink-2);
	}

	.act {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 6px;
		min-width: 34px;
		height: 34px;
		padding: 0 8px;
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--ink);
		font-size: 0.8125rem;
		cursor: pointer;
	}

	.act.wide {
		padding: 0 12px;
	}

	.act.copied {
		color: var(--ok);
		border-color: var(--ok);
	}

	pre {
		flex: 1;
		margin: 0;
		padding: 14px 16px;
		overflow: auto;
		max-height: 640px;
		font-size: 0.8rem;
		line-height: 1.6;
	}

	.c {
		color: var(--code-muted);
	}

	.k {
		color: var(--code-keyword);
	}

	.s {
		color: var(--code-string);
	}

	.f {
		display: inline-block;
		min-width: 9ch;
		border-bottom: 1px dashed var(--warn);
	}

	@media (max-width: 860px) {
		.gen {
			grid-template-columns: 1fr;
		}

		.side {
			border-right: 0;
			border-bottom: 1px solid var(--rule);
		}

		pre {
			max-height: 420px;
		}

		.module {
			padding: 10px 4px;
		}
	}
</style>
