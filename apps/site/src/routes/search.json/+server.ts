import { json } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { searchIndex } from '#lib/server/content.ts';

export const prerender = true;

export async function GET() {
	const base = resolve('/').replace(/\/$/, '');
	return json(await searchIndex(base));
}
