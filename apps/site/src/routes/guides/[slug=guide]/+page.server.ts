import { error } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { getDoc, listDocs, navigation } from '#lib/server/content.ts';
import { widgetData } from '#lib/server/widgets.ts';
import type { EntryGenerator, PageServerLoad } from './$types';

export const entries: EntryGenerator = () => listDocs('guides').map((doc) => ({ slug: doc.slug }));

export const load: PageServerLoad = async ({ params }) => {
	const base = resolve('/').replace(/\/$/, '');
	const doc = await getDoc('guides', params.slug, base);
	if (!doc) error(404, 'Ce guide n’existe pas.');
	return { doc, nav: navigation('guides'), widgets: widgetData(doc.segments, base) };
};
