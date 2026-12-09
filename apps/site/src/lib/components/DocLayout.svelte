<script lang="ts">
	import ArrowLeft from '@lucide/svelte/icons/arrow-left';
	import ArrowRight from '@lucide/svelte/icons/arrow-right';
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import PanelLeft from '@lucide/svelte/icons/panel-left';
	import { onMount } from 'svelte';
	import { enhance } from '#lib/actions.ts';
	import { link } from '#lib/paths.ts';
	import type { Doc, NavGroup } from '#lib/server/content.ts';
	import type { WidgetData } from '#lib/server/widgets.ts';
	import { site } from '#lib/site.svelte.ts';
	import { siteConfig } from '#lib/siteConfig.ts';
	import DomainBar from './DomainBar.svelte';
	import Widget from './Widget.svelte';

	let {
		doc,
		nav,
		widgets,
		section,
		domainBar = false
	}: { doc: Doc; nav: NavGroup[]; widgets: WidgetData; section: { label: string; href: string }; domainBar?: boolean } = $props();

	let collapsed = $state(false);
	let active = $state('');
	let progress = $state<HTMLElement>();
	let article = $state<HTMLElement>();

	const groupLabel = $derived(nav.find((group) => group.items.some((item) => item.slug === doc.slug))?.label ?? '');
	const toc = $derived(doc.headings.filter((heading) => heading.level === 2 || heading.level === 3));

	function measure(): void {
		const root = document.documentElement;
		const total = root.scrollHeight - window.innerHeight;
		const ratio = total <= 0 ? 0 : Math.min(1, Math.max(0, window.scrollY / total));
		progress?.style.setProperty('transform', `scaleX(${ratio})`);
		let current = '';
		for (const heading of toc) {
			const node = document.getElementById(heading.id);
			if (node && node.getBoundingClientRect().top <= 120) current = heading.id;
		}
		active = current;
	}

	onMount(() => {
		try {
			collapsed = localStorage.getItem('rcord-site-sidebar') === 'closed';
		} catch {
			collapsed = false;
		}
		let frame = 0;
		const schedule = () => {
			cancelAnimationFrame(frame);
			frame = requestAnimationFrame(measure);
		};
		window.addEventListener('scroll', schedule, { passive: true });
		window.addEventListener('resize', schedule);
		schedule();
		return () => {
			cancelAnimationFrame(frame);
			window.removeEventListener('scroll', schedule);
			window.removeEventListener('resize', schedule);
		};
	});

	$effect(() => {
		void doc.slug;
		queueMicrotask(measure);
	});

	function toggle(): void {
		collapsed = !collapsed;
		try {
			localStorage.setItem('rcord-site-sidebar', collapsed ? 'closed' : 'open');
		} catch {
			return;
		}
	}
</script>

<svelte:head>
	<title>{doc.title} · {siteConfig.name}</title>
	<meta name="description" content={doc.summary} />
</svelte:head>

<div class="progress" aria-hidden="true"><span bind:this={progress}></span></div>

<div class="wrap shell" class:collapsed>
	<aside class="sidebar" aria-label="Sommaire de la section">
		<details class="mobile-nav">
			<summary>{section.label} : {doc.nav}</summary>
			<div class="groups">
				{#each nav as group (group.id)}
					<p class="group">{group.label}</p>
					{#each group.items as item (item.slug)}
						<a href={link(item.path)} aria-current={item.slug === doc.slug ? 'page' : undefined}>{item.nav}</a>
					{/each}
				{/each}
			</div>
		</details>
		<div class="desktop-nav">
			<button type="button" class="collapse" onclick={toggle} aria-expanded={!collapsed} aria-controls="doc-nav" aria-label={collapsed ? 'Afficher le sommaire' : `${section.label} : replier le sommaire`}>
				<PanelLeft size={16} strokeWidth={1.75} aria-hidden="true" />
				{#if !collapsed}<span>{section.label}</span>{/if}
			</button>
			<nav id="doc-nav" hidden={collapsed} aria-label={section.label}>
				{#each nav as group (group.id)}
					<details open={group.items.some((item) => item.slug === doc.slug) || nav.length < 3}>
						<summary><ChevronRight size={13} strokeWidth={2} aria-hidden="true" />{group.label}</summary>
						{#each group.items as item (item.slug)}
							<a href={link(item.path)} aria-current={item.slug === doc.slug ? 'page' : undefined}>{item.nav}</a>
						{/each}
					</details>
				{/each}
			</nav>
		</div>
	</aside>

	<article bind:this={article}>
		<nav class="crumbs" aria-label="Fil d’Ariane">
			<a href={link('/')}>rcord</a>
			<ChevronRight size={13} strokeWidth={1.75} aria-hidden="true" />
			<a href={link(section.href)}>{section.label}</a>
			{#if groupLabel && nav.length > 1}
				<ChevronRight size={13} strokeWidth={1.75} aria-hidden="true" />
				<span>{groupLabel}</span>
			{/if}
		</nav>
		<header class="top">
			<h1>{doc.title}</h1>
			<p class="summary">{doc.summary}</p>
		</header>
		{#if domainBar}
			<div class="domain"><DomainBar /></div>
		{/if}
		<div class="prose" use:enhance={{ domain: site.domain, key: doc.path }}>
			{#each doc.segments as segment, index (doc.path + index)}
				{#if segment.kind === 'html'}
					{@html segment.html}
				{:else}
					<Widget name={segment.name} data={widgets} />
				{/if}
			{/each}
		</div>
		<nav class="pager" aria-label="Pages voisines">
			{#if doc.previous}
				<a class="prev" href={link(doc.previous.path)}>
					<span class="dir"><ArrowLeft size={14} strokeWidth={1.75} aria-hidden="true" />Précédent</span>
					<span class="name">{doc.previous.nav}</span>
				</a>
			{:else}
				<span></span>
			{/if}
			{#if doc.next}
				<a class="next" href={link(doc.next.path)}>
					<span class="dir">Suivant<ArrowRight size={14} strokeWidth={1.75} aria-hidden="true" /></span>
					<span class="name">{doc.next.nav}</span>
				</a>
			{/if}
		</nav>
	</article>

	<aside class="toc" aria-label="Sur cette page">
		{#if toc.length > 1}
			<p class="toc-title">Sur cette page</p>
			<ul>
				{#each toc as heading (heading.id)}
					<li class:sub={heading.level === 3}>
						<a href="#{heading.id}" aria-current={active === heading.id ? 'location' : undefined}>{heading.text}</a>
					</li>
				{/each}
			</ul>
		{/if}
	</aside>
</div>

<style>
	.progress {
		position: fixed;
		top: var(--nav-h);
		left: 0;
		right: 0;
		z-index: 39;
		height: 2px;
		pointer-events: none;
	}

	.progress span {
		display: block;
		height: 100%;
		background: var(--accent-fill);
		transform: scaleX(0);
		transform-origin: 0 50%;
		will-change: transform;
	}

	.shell {
		display: grid;
		grid-template-columns: 248px minmax(0, 1fr) 208px;
		gap: 44px;
		align-items: start;
		padding-top: 28px;
	}

	.shell.collapsed {
		grid-template-columns: 40px minmax(0, 1fr) 208px;
	}

	.sidebar,
	.toc {
		position: sticky;
		top: calc(var(--nav-h) + 24px);
		max-height: calc(100vh - var(--nav-h) - 40px);
		overflow-y: auto;
		overscroll-behavior: contain;
	}

	.mobile-nav {
		display: none;
	}

	.collapse {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		height: 32px;
		padding: 0 8px;
		margin-left: -8px;
		border: 0;
		border-radius: var(--radius);
		background: transparent;
		color: var(--ink-2);
		font-family: var(--font-mono);
		font-size: 0.75rem;
		cursor: pointer;
	}

	.collapse:hover {
		background: var(--surface-2);
		color: var(--ink);
	}

	#doc-nav {
		margin-top: 10px;
	}

	#doc-nav details {
		border-top: 1px solid var(--rule);
		padding: 6px 0;
	}

	#doc-nav summary {
		display: flex;
		align-items: center;
		gap: 6px;
		min-height: 30px;
		font-size: 0.8rem;
		font-weight: 640;
		cursor: pointer;
		list-style: none;
	}

	#doc-nav summary::-webkit-details-marker {
		display: none;
	}

	#doc-nav summary :global(svg) {
		color: var(--ink-3);
		transition: transform 0.3s var(--ease);
	}

	#doc-nav details[open] summary :global(svg) {
		transform: rotate(90deg);
	}

	#doc-nav a,
	.groups a {
		display: block;
		padding: 5px 10px 5px 19px;
		border-left: 1px solid var(--rule);
		margin-left: 6px;
		color: var(--ink-2);
		font-size: 0.875rem;
		line-height: 1.35;
		text-decoration: none;
	}

	#doc-nav a:hover,
	.groups a:hover {
		color: var(--ink);
	}

	#doc-nav a[aria-current='page'],
	.groups a[aria-current='page'] {
		border-left: 2px solid var(--accent-fill);
		padding-left: 18px;
		color: var(--ink);
		font-weight: 600;
	}

	article {
		min-width: 0;
		padding-bottom: 40px;
	}

	.crumbs {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		font-size: 0.8rem;
		color: var(--ink-2);
	}

	.crumbs a {
		color: var(--ink-2);
		text-decoration: none;
	}

	.crumbs a:hover {
		color: var(--ink);
		text-decoration: underline;
	}

	.top {
		margin-top: 18px;
		padding-bottom: 22px;
		border-bottom: 1px solid var(--rule);
	}

	h1 {
		font-size: clamp(2rem, 1.3rem + 2.4vw, 2.9rem);
		max-width: 20ch;
	}

	.summary {
		margin-top: 14px;
		max-width: 62ch;
		font-size: 1.12rem;
		line-height: 1.5;
		color: var(--ink-2);
	}

	.domain {
		position: sticky;
		top: calc(var(--nav-h) + 8px);
		z-index: 20;
		margin-top: 18px;
	}

	.prose {
		margin-top: 26px;
	}

	.pager {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 14px;
		margin-top: 56px;
		padding-top: 22px;
		border-top: 1px solid var(--rule);
	}

	.pager a {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 14px 16px;
		border: 1px solid var(--rule);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--ink);
		text-decoration: none;
		transition: border-color 0.2s ease;
	}

	.pager a:hover {
		border-color: var(--ink-3);
	}

	.pager .next {
		grid-column: 2;
		text-align: right;
		align-items: flex-end;
	}

	.dir {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-family: var(--font-mono);
		font-size: 0.72rem;
		color: var(--ink-2);
	}

	.name {
		font-family: var(--font-display);
		font-weight: 620;
		letter-spacing: -0.02em;
		font-size: 1.05rem;
	}

	.toc-title {
		font-family: var(--font-mono);
		font-size: 0.75rem;
		color: var(--ink-2);
		margin-bottom: 8px;
	}

	.toc ul {
		list-style: none;
		margin: 0;
		padding: 0;
		border-left: 1px solid var(--rule);
	}

	.toc a {
		display: block;
		padding: 4px 0 4px 12px;
		margin-left: -1px;
		border-left: 1px solid transparent;
		color: var(--ink-2);
		font-size: 0.8125rem;
		line-height: 1.35;
		text-decoration: none;
		transition:
			color 0.2s ease,
			border-color 0.2s ease;
	}

	.toc .sub a {
		padding-left: 24px;
	}

	.toc a:hover {
		color: var(--ink);
	}

	.toc a[aria-current='location'] {
		color: var(--accent);
		border-left-color: var(--accent);
	}

	@media (max-width: 1180px) {
		.shell,
		.shell.collapsed {
			grid-template-columns: 220px minmax(0, 1fr);
			gap: 32px;
		}

		.shell.collapsed {
			grid-template-columns: 40px minmax(0, 1fr);
		}

		.toc {
			display: none;
		}
	}

	@media (max-width: 860px) {
		.shell,
		.shell.collapsed {
			grid-template-columns: minmax(0, 1fr);
			gap: 18px;
			padding-top: 16px;
		}

		.sidebar {
			position: static;
			max-height: none;
		}

		.desktop-nav {
			display: none;
		}

		.mobile-nav {
			display: block;
			border: 1px solid var(--rule-strong);
			border-radius: var(--radius);
			background: var(--surface);
		}

		.mobile-nav summary {
			display: flex;
			align-items: center;
			min-height: 44px;
			padding: 0 14px;
			font-size: 0.9rem;
			font-weight: 600;
			cursor: pointer;
		}

		.groups {
			padding: 0 14px 12px;
		}

		.group {
			margin: 12px 0 4px;
			font-family: var(--font-mono);
			font-size: 0.72rem;
			color: var(--ink-2);
		}

		.groups a {
			padding-top: 11px;
			padding-bottom: 11px;
		}

		.domain {
			position: static;
		}

		.pager {
			grid-template-columns: 1fr;
		}

		.pager .next {
			grid-column: 1;
		}
	}
</style>
