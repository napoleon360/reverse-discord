import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

const requested = (process.env.SITE_BASE ?? '/').trim();
const trimmed = requested.replace(/^\/+|\/+$/g, '');
if (!/^[A-Za-z0-9._~\/-]*$/.test(trimmed)) {
	throw new Error(`SITE_BASE must be a URL path such as /reverse-discord/, received "${requested}"`);
}
const base = trimmed === '' ? '' : `/${trimmed}`;

const root = readFileSync(new URL('./node_modules/@sveltejs/kit/src/runtime/components/root.svelte', import.meta.url), 'utf8');
const announcer = /id="svelte-announcer"[^>]*?style="([^"]+)"/.exec(root)?.[1];
if (!announcer) throw new Error('the SvelteKit route announcer style was not found: update the CSP hash source');
const announcerHash = `sha256-${createHash('sha256').update(announcer).digest('base64')}` as const;

export default defineConfig({
	plugins: [
		sveltekit({
			adapter: adapter({ pages: 'dist', assets: 'dist', fallback: '404.html', strict: true }),
			files: { assets: 'public' },
			paths: { base: base as '' | `/${string}`, relative: false },
			csp: {
				mode: 'hash',
				directives: {
					'default-src': ['self'],
					'script-src': ['self'],
					'style-src': ['self'],
					'style-src-attr': ['unsafe-hashes', announcerHash],
					'img-src': ['self', 'data:'],
					'font-src': ['self'],
					'connect-src': ['self'],
					'object-src': ['none'],
					'base-uri': ['self'],
					'form-action': ['none']
				}
			},
			prerender: {
				handleHttpError: 'fail',
				handleMissingId: 'fail',
				handleUnseenRoutes: 'fail'
			}
		})
	],
	build: { target: 'es2022', assetsInlineLimit: 0 }
});
