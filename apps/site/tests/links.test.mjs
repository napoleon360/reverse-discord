import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { relative } from 'node:path';
import { test } from 'node:test';
import { locate } from '../scripts/serve.mjs';
import { DIST, read, walkDist } from './helpers.mjs';

const BASE = (process.env.SITE_BASE ?? '/').replace(/\/+$/, '');

function attributes(html, name) {
	const values = [];
	const pattern = new RegExp(`\\s${name}="([^"]*)"`, 'g');
	for (const match of html.matchAll(pattern)) values.push(match[1].replaceAll('&amp;', '&'));
	return values;
}

function ids(html) {
	return new Set(attributes(html, 'id'));
}

test('le site est construit', () => {
	assert.ok(existsSync(DIST), 'dist/ est absent : lancez npm run build avant npm test');
	for (const file of ['index.html', '404.html', '_redirects', '.nojekyll', 'search.json', 'theme-init.js']) {
		assert.ok(locate(DIST, `/${file}`), `${file} manque dans dist/`);
	}
});

test('aucun lien interne ni aucune ancre ne sont cassés', () => {
	const pages = walkDist((path) => path.endsWith('.html'));
	assert.ok(pages.length >= 38, `seulement ${pages.length} pages prérendues`);
	const cache = new Map();
	const idsOf = (file) => {
		if (!cache.has(file)) cache.set(file, ids(read(file)));
		return cache.get(file);
	};
	const broken = [];
	let checked = 0;
	for (const page of pages) {
		const html = read(page);
		const name = relative(DIST, page).replaceAll('\\', '/');
		if (name === '404.html') continue;
		const own = `/${name.replace(/(^|\/)index\.html$/, '').replace(/\.html$/, '')}`;
		for (const raw of [...attributes(html, 'href'), ...attributes(html, 'src')]) {
			if (/^(https?:|mailto:|data:|rcord:)/.test(raw)) continue;
			checked += 1;
			const [pathPart, anchor] = raw.split('#');
			let path = pathPart === '' ? own : pathPart;
			if (!path.startsWith('/')) {
				broken.push(`${name}: lien relatif « ${raw} »`);
				continue;
			}
			if (BASE !== '' && pathPart !== '') {
				if (path !== BASE && !path.startsWith(`${BASE}/`)) {
					broken.push(`${name}: « ${raw} » sort du chemin de base ${BASE}`);
					continue;
				}
				path = path.slice(BASE.length) || '/';
			}
			const target = locate(DIST, path.split('?')[0]);
			if (!target) {
				broken.push(`${name}: « ${raw} » ne mène à aucun fichier`);
				continue;
			}
			if (anchor && target.endsWith('.html') && !idsOf(target).has(decodeURIComponent(anchor))) {
				broken.push(`${name}: l’ancre « #${anchor} » manque dans ${relative(DIST, target)}`);
			}
		}
	}
	assert.ok(checked > 1500, `seulement ${checked} liens contrôlés`);
	assert.deepEqual(broken, []);
});

test('chaque entrée de recherche mène à une page et à une ancre réelles', () => {
	const entries = JSON.parse(read(locate(DIST, '/search.json')));
	assert.ok(entries.length > 400, `seulement ${entries.length} entrées de recherche`);
	const cache = new Map();
	const broken = [];
	for (const entry of entries) {
		const [pathPart, anchor] = entry.href.split('#');
		const path = BASE !== '' && pathPart.startsWith(BASE) ? pathPart.slice(BASE.length) || '/' : pathPart;
		const target = locate(DIST, path);
		if (!target) {
			broken.push(`${entry.title}: ${entry.href}`);
			continue;
		}
		if (!anchor) continue;
		if (!cache.has(target)) cache.set(target, ids(read(target)));
		if (!cache.get(target).has(decodeURIComponent(anchor))) broken.push(`${entry.title}: ancre #${anchor} absente`);
	}
	assert.deepEqual(broken, []);
});

test('aucune ressource externe n’est chargée et la CSP est posée', () => {
	const offenders = [];
	for (const page of walkDist((path) => path.endsWith('.html'))) {
		const html = read(page);
		const name = relative(DIST, page);
		if (!/<meta http-equiv="content-security-policy"/i.test(html)) offenders.push(`${name}: CSP absente`);
		if (/\sstyle="/.test(html)) offenders.push(`${name}: attribut style en ligne`);
		for (const tag of html.matchAll(/<(script|img|link|iframe|source|video|audio)\b[^>]*>/g)) {
			if (/\s(src|href)="https?:/.test(tag[0])) offenders.push(`${name}: ${tag[0].slice(0, 120)}`);
		}
	}
	for (const sheet of walkDist((path) => path.endsWith('.css'))) {
		if (/url\(\s*["']?https?:/.test(read(sheet))) offenders.push(`${relative(DIST, sheet)}: url() externe`);
		if (/@import/.test(read(sheet))) offenders.push(`${relative(DIST, sheet)}: @import`);
	}
	assert.deepEqual(offenders, []);
});
