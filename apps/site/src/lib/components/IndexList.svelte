<script lang="ts">
	import ArrowRight from '@lucide/svelte/icons/arrow-right';
	import type { Snippet } from 'svelte';
	import { link } from '#lib/paths.ts';
	import type { NavGroup } from '#lib/server/content.ts';

	let { title, intro, groups, children }: { title: string; intro: string; groups: NavGroup[]; children?: Snippet } = $props();
</script>

<div class="wrap page">
	<header>
		<h1>{title}</h1>
		<p class="intro">{intro}</p>
	</header>
	{#if children}{@render children()}{/if}
	{#each groups as group (group.id)}
		<section class="group" aria-labelledby="group-{group.id}">
			<div class="side">
				<h2 id="group-{group.id}">{group.label}</h2>
				<p class="count">{group.items.length} page{group.items.length > 1 ? 's' : ''}</p>
			</div>
			<ul>
				{#each group.items as item (item.slug)}
					<li>
						<a href={link(item.path)}>
							<span class="name">{item.title}</span>
							<span class="summary">{item.summary}</span>
							<span class="go" aria-hidden="true"><ArrowRight size={18} strokeWidth={1.75} /></span>
						</a>
					</li>
				{/each}
			</ul>
		</section>
	{/each}
</div>

<style>
	.page {
		padding-top: 56px;
	}

	h1 {
		font-size: clamp(2.4rem, 1.5rem + 3.4vw, 4rem);
		max-width: 16ch;
	}

	.intro {
		margin-top: 18px;
		max-width: 60ch;
		font-size: 1.15rem;
		line-height: 1.5;
		color: var(--ink-2);
	}

	.group {
		display: grid;
		grid-template-columns: 260px minmax(0, 1fr);
		gap: 32px;
		margin-top: 56px;
		padding-top: 20px;
		border-top: 1px solid var(--ink);
	}

	.side {
		position: sticky;
		top: calc(var(--nav-h) + 20px);
		align-self: start;
	}

	h2 {
		font-size: 1.5rem;
	}

	.count {
		margin-top: 6px;
		font-family: var(--font-mono);
		font-size: 0.75rem;
		color: var(--ink-2);
	}

	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	li + li {
		border-top: 1px solid var(--rule);
	}

	a {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 24px;
		gap: 4px 20px;
		padding: 16px 4px 16px 0;
		color: var(--ink);
		text-decoration: none;
	}

	li:first-child a {
		padding-top: 2px;
	}

	.name {
		font-family: var(--font-display);
		font-weight: 620;
		font-size: 1.22rem;
		letter-spacing: -0.02em;
	}

	.summary {
		grid-column: 1;
		color: var(--ink-2);
		max-width: 68ch;
	}

	.go {
		grid-column: 2;
		grid-row: 1 / span 2;
		align-self: center;
		color: var(--ink-3);
		transition:
			transform 0.35s var(--ease),
			color 0.2s ease;
	}

	a:hover .go,
	a:focus-visible .go {
		transform: translateX(5px);
		color: var(--accent);
	}

	a:hover .name {
		text-decoration: underline;
		text-decoration-thickness: 2px;
		text-underline-offset: 4px;
	}

	@media (max-width: 860px) {
		.page {
			padding-top: 32px;
		}

		.group {
			grid-template-columns: 1fr;
			gap: 14px;
			margin-top: 40px;
		}

		.side {
			position: static;
		}
	}
</style>
