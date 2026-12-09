<script lang="ts">
	import type { WidgetData } from '#lib/server/widgets.ts';
	import EnvGenerator from './widgets/EnvGenerator.svelte';
	import EnvReference from './widgets/EnvReference.svelte';
	import Faq from './widgets/Faq.svelte';
	import NexCommands from './widgets/NexCommands.svelte';
	import Shortcuts from './widgets/Shortcuts.svelte';
	import Troubleshooting from './widgets/Troubleshooting.svelte';

	let { name, data }: { name: string; data: WidgetData } = $props();
</script>

<div class="widget" data-widget={name}>
	{#if name === 'env-generator'}
		<EnvGenerator />
	{:else if name === 'env-reference' && data.envReference}
		<EnvReference data={data.envReference} />
	{:else if name === 'nex-commands' && data.nexCommands}
		<NexCommands data={data.nexCommands} />
	{:else if name === 'shortcuts' && data.shortcuts}
		<Shortcuts data={data.shortcuts} />
	{:else if name === 'troubleshooting' && data.troubleshooting}
		<Troubleshooting data={data.troubleshooting} />
	{:else if name === 'faq-utilisateurs' && data.faqUsers}
		<Faq data={data.faqUsers} />
	{:else if name === 'faq-administrateurs' && data.faqAdmins}
		<Faq data={data.faqAdmins} />
	{/if}
</div>

<style>
	.widget {
		margin-top: 1.2em;
	}
</style>
