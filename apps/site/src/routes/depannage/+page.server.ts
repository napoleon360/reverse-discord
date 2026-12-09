import { error } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { getDoc, navigation } from '#lib/server/content.ts';
import { widgetData } from '#lib/server/widgets.ts';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async () => {
	const base = resolve('/').replace(/\/$/, '');
	const doc = await getDoc('pages', 'depannage', base);
	if (!doc) error(404, 'Cette page n’existe pas.');
	return { doc, nav: navigation('pages'), widgets: widgetData(doc.segments, base) };
};
