import { error } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { getDoc, listDocs, navigation } from '#lib/server/content.ts';
import { widgetData } from '#lib/server/widgets.ts';
import type { EntryGenerator, PageServerLoad } from './$types';

export const entries: EntryGenerator = () => listDocs('fonctionnalites').map((doc) => ({ slug: doc.slug }));

export const load: PageServerLoad = async ({ params }) => {
	const base = resolve('/').replace(/\/$/, '');
	const doc = await getDoc('fonctionnalites', params.slug, base);
	if (!doc) error(404, 'Cette page n’existe pas.');
	return { doc, nav: navigation('fonctionnalites'), widgets: widgetData(doc.segments, base) };
};
