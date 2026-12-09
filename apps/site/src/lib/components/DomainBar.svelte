<script lang="ts">
	import Globe from '@lucide/svelte/icons/globe';
	import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
	import { site } from '#lib/site.svelte.ts';
	import { siteConfig } from '#lib/siteConfig.ts';

	const changed = $derived(site.domain.origin !== siteConfig.defaultDomain);
</script>

<div class="bar" data-testid="domain-bar">
	<label for="domain-input">
		<Globe size={16} strokeWidth={1.75} aria-hidden="true" />
		<span>Votre instance</span>
	</label>
	<input
		id="domain-input"
		class="input mono"
		type="url"
		inputmode="url"
		value={site.domainInput}
		oninput={(event) => site.setDomain(event.currentTarget.value)}
		placeholder="https://chat.exemple.fr"
		spellcheck="false"
		autocomplete="off"
		aria-describedby="domain-state"
		aria-invalid={site.domainError !== ''}
		data-testid="domain-input"
	/>
	{#if changed}
		<button type="button" class="reset" onclick={() => site.resetDomain()} aria-label="Revenir à l’exemple">
			<RotateCcw size={15} strokeWidth={1.75} aria-hidden="true" />
		</button>
	{/if}
	<p id="domain-state" class="state" class:error={site.domainError !== ''} aria-live="polite">
		{#if site.domainError}
			{site.domainError}
		{:else if site.domain.ip && !site.domain.local}
			Adresse IP : les passkeys exigent un nom de domaine. Le reste des guides est adapté.
		{:else if site.domain.local && site.domain.host !== 'localhost'}
			Boucle locale : les passkeys exigent <code>localhost</code>, pas <code>{site.domain.host}</code>.
		{:else}
			Les adresses de retour, le Caddyfile et les commandes de ces guides utilisent <code>{site.domain.host}</code>.
		{/if}
	</p>
</div>

<style>
	.bar {
		display: grid;
		grid-template-columns: auto minmax(180px, 420px) 34px;
		justify-content: start;
		align-items: center;
		gap: 6px 12px;
		padding: 10px 14px;
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius);
		background: var(--surface);
	}

	label {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		font-size: 0.85rem;
		font-weight: 600;
		white-space: nowrap;
	}

	.input {
		min-height: 36px;
		min-width: 0;
		width: 100%;
	}

	.input[aria-invalid='true'] {
		border-color: var(--warn);
	}

	.reset {
		display: grid;
		place-items: center;
		width: 34px;
		height: 34px;
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius);
		background: var(--surface);
		cursor: pointer;
	}

	.state {
		grid-column: 1 / -1;
		overflow-wrap: anywhere;
		font-size: 0.8rem;
		color: var(--ink-2);
		line-height: 1.4;
		min-width: 0;
	}

	.state.error {
		color: var(--warn);
	}

	.state code {
		font-size: 0.78rem;
	}

	@media (max-width: 900px) {
		.bar {
			grid-template-columns: minmax(0, 1fr) auto;
		}

		label,
		.state {
			grid-column: 1 / -1;
		}

		.input {
			min-height: 44px;
		}

		.reset {
			width: 44px;
			height: 44px;
		}
	}
</style>
