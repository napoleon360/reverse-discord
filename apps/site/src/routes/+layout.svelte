<script lang="ts">
	import '@fontsource-variable/bricolage-grotesque/wght.css';
	import '@fontsource-variable/ibm-plex-sans/wght.css';
	import '@fontsource-variable/jetbrains-mono/wght.css';
	import '#lib/styles/site.css';
	import { onMount, type Snippet } from 'svelte';
	import { goto, onNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import Nav from '#lib/components/Nav.svelte';
	import Footer from '#lib/components/Footer.svelte';
	import SearchPalette from '#lib/components/SearchPalette.svelte';
	import { stripBase } from '#lib/paths.ts';
	import { site } from '#lib/site.svelte.ts';

	let { children }: { children: Snippet } = $props();

	onMount(() => {
		site.start();
		if (page.route.id === '/' && stripBase(window.location.pathname) !== '/') {
			void goto(`${window.location.pathname}${window.location.search}${window.location.hash}`, { replaceState: true });
		}
		const keys = (event: KeyboardEvent) => {
			if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
				event.preventDefault();
				site.paletteOpen = !site.paletteOpen;
			}
		};
		window.addEventListener('keydown', keys);
		return () => window.removeEventListener('keydown', keys);
	});

	onNavigate((navigation) => {
		if (!document.startViewTransition) return;
		if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
		if (navigation.from?.url.pathname === navigation.to?.url.pathname) return;
		return new Promise<void>((done) => {
			document.startViewTransition(async () => {
				done();
				await navigation.complete;
			});
		});
	});
</script>

<a class="skip" href="#contenu">Aller au contenu</a>
<Nav />
<main id="contenu" tabindex="-1">
	{@render children()}
</main>
<Footer />
<SearchPalette />

<style>
	main {
		flex: 1;
		min-width: 0;
		outline: none;
	}
</style>
