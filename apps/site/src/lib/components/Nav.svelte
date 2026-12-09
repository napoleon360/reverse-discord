<script lang="ts">
	import GitBranch from '@lucide/svelte/icons/git-branch';
	import Menu from '@lucide/svelte/icons/menu';
	import Moon from '@lucide/svelte/icons/moon';
	import Search from '@lucide/svelte/icons/search';
	import Sun from '@lucide/svelte/icons/sun';
	import X from '@lucide/svelte/icons/x';
	import { page } from '$app/state';
	import { slider } from '#lib/actions.ts';
	import { NAV } from '#lib/nav.ts';
	import { link, stripBase } from '#lib/paths.ts';
	import { site } from '#lib/site.svelte.ts';
	import { siteConfig } from '#lib/siteConfig.ts';

	let open = $state(false);
	const current = $derived(stripBase(page.url.pathname));

	$effect(() => {
		void current;
		open = false;
	});
</script>

<header class="bar">
	<div class="wrap inner">
		<a class="brand" href={link('/')}>
			<span class="mark" aria-hidden="true">r</span>
			<span class="word">rcord</span>
		</a>
		<nav class="links" aria-label="Navigation principale" use:slider={current}>
			{#each NAV as item (item.href)}
				{@const active = item.match(current)}
				<a href={link(item.href)} data-active={active} aria-current={active ? 'page' : undefined}>{item.label}</a>
			{/each}
			<span class="slide" data-slider aria-hidden="true"></span>
		</nav>
		<div class="tools">
			<button class="search" type="button" onclick={() => (site.paletteOpen = true)} aria-label="Rechercher Ctrl K" aria-keyshortcuts="Control+K" data-testid="search-open">
				<Search size={16} strokeWidth={1.75} aria-hidden="true" />
				<span class="search-label">Rechercher</span>
				<kbd>Ctrl K</kbd>
			</button>
			<a class="icon" href={siteConfig.repoUrl} target="_blank" rel="noopener noreferrer" aria-label="Dépôt GitHub de rcord">
				<GitBranch size={18} strokeWidth={1.75} aria-hidden="true" />
			</a>
			<button
				class="icon"
				type="button"
				onclick={() => site.toggleTheme()}
				aria-label={site.theme === 'dark' ? 'Passer au thème clair' : 'Passer au thème sombre'}
				data-testid="theme-toggle"
			>
				<span class="swap" data-theme-icon={site.theme}>
					<Sun size={18} strokeWidth={1.75} aria-hidden="true" />
					<Moon size={18} strokeWidth={1.75} aria-hidden="true" />
				</span>
			</button>
			<button class="icon burger" type="button" onclick={() => (open = !open)} aria-expanded={open} aria-controls="menu-mobile" aria-label={open ? 'Fermer le menu' : 'Ouvrir le menu'}>
				{#if open}
					<X size={20} strokeWidth={1.75} aria-hidden="true" />
				{:else}
					<Menu size={20} strokeWidth={1.75} aria-hidden="true" />
				{/if}
			</button>
		</div>
	</div>
	<nav id="menu-mobile" class="mobile" class:open aria-label="Navigation mobile" hidden={!open}>
		{#each NAV as item (item.href)}
			{@const active = item.match(current)}
			<a href={link(item.href)} aria-current={active ? 'page' : undefined}>{item.label}</a>
		{/each}
	</nav>
</header>

<style>
	.bar {
		position: sticky;
		top: 0;
		z-index: 40;
		background: var(--bg);
		border-bottom: 1px solid var(--rule);
		view-transition-name: site-nav;
	}

	.inner {
		display: flex;
		align-items: center;
		gap: 20px;
		height: var(--nav-h);
	}

	.brand {
		display: inline-flex;
		align-items: center;
		gap: 9px;
		color: var(--ink);
		text-decoration: none;
		flex: none;
	}

	.mark {
		display: grid;
		place-items: center;
		width: 26px;
		height: 26px;
		border-radius: 6px;
		background: var(--accent-fill);
		color: var(--on-accent);
		font-family: var(--font-display);
		font-weight: 760;
		font-size: 1.05rem;
		line-height: 1;
		padding-bottom: 2px;
	}

	.word {
		font-family: var(--font-display);
		font-weight: 700;
		font-size: 1.22rem;
		letter-spacing: -0.045em;
	}

	.links {
		position: relative;
		display: flex;
		align-items: stretch;
		gap: 2px;
		height: 100%;
		margin-left: 8px;
		min-width: 0;
	}

	.links a {
		display: inline-flex;
		align-items: center;
		padding: 0 10px;
		color: var(--ink-2);
		font-size: 0.875rem;
		font-weight: 500;
		text-decoration: none;
		white-space: nowrap;
		transition: color 0.2s ease;
	}

	.links a:hover,
	.links a[aria-current='page'] {
		color: var(--ink);
	}

	.slide {
		position: absolute;
		left: 0;
		bottom: -1px;
		height: 2px;
		width: 0;
		background: var(--accent-fill);
		opacity: 0;
		transition:
			transform 0.45s var(--ease),
			width 0.45s var(--ease),
			opacity 0.2s ease;
		pointer-events: none;
	}

	.tools {
		display: flex;
		align-items: center;
		gap: 4px;
		margin-left: auto;
		flex: none;
	}

	.search {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		height: 36px;
		padding: 0 8px 0 10px;
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--ink-2);
		font-size: 0.8125rem;
		cursor: pointer;
		margin-right: 4px;
	}

	.search:hover {
		color: var(--ink);
		border-color: var(--ink-3);
	}

	.search kbd {
		padding: 1px 5px;
		border: 1px solid var(--rule);
		border-radius: 4px;
		background: var(--surface-2);
		font-size: 0.6875rem;
		color: var(--ink-2);
	}

	.icon {
		display: grid;
		place-items: center;
		width: 36px;
		height: 36px;
		border: 0;
		border-radius: var(--radius);
		background: transparent;
		color: var(--ink-2);
		cursor: pointer;
	}

	.icon:hover {
		background: var(--surface-2);
		color: var(--ink);
	}

	.swap {
		position: relative;
		display: grid;
		width: 18px;
		height: 18px;
	}

	.swap :global(svg) {
		grid-area: 1 / 1;
		transition:
			transform 0.5s var(--ease),
			opacity 0.25s ease;
	}

	.swap[data-theme-icon='dark'] :global(svg:first-child),
	.swap[data-theme-icon='light'] :global(svg:last-child) {
		opacity: 0;
		transform: rotate(-70deg) scale(0.5);
	}

	.burger {
		display: none;
	}

	.mobile {
		display: none;
	}

	@media (max-width: 1180px) {
		.links {
			display: none;
		}

		.burger {
			display: grid;
		}

		.mobile.open {
			display: grid;
			grid-template-columns: 1fr 1fr;
			border-top: 1px solid var(--rule);
			background: var(--bg);
			padding: 8px var(--gutter) 14px;
		}

		.mobile a {
			display: flex;
			align-items: center;
			min-height: 44px;
			color: var(--ink);
			font-weight: 500;
			text-decoration: none;
			border-bottom: 1px solid var(--rule);
		}

		.mobile a[aria-current='page'] {
			color: var(--accent);
		}
	}

	@media (max-width: 560px) {
		.search-label,
		.search kbd {
			display: none;
		}

		.search {
			width: 36px;
			padding: 0;
			justify-content: center;
			border-color: transparent;
			background: transparent;
			margin-right: 0;
		}

		.icon,
		.search {
			width: 44px;
			height: 44px;
		}

		.inner {
			gap: 8px;
		}

		.tools {
			gap: 0;
		}
	}
</style>
