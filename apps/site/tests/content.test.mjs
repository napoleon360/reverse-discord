import assert from 'node:assert/strict';
import { join, relative } from 'node:path';
import { test } from 'node:test';
import { REPO, SITE, read, sources, walk } from './helpers.mjs';

const nex = JSON.parse(read(join(SITE, 'src', 'content', 'data', 'nex-commands.json')));
const STARTER = new Set(['/radio']);
const MARKS = [['TO', 'DO'], ['FIX', 'ME']].map((parts) => parts.join(''));
const PATHS = new Set(['/metrics', '/health', '/gateway', '/api', '/tmp', '/download', '/guides', '/securite', '/faq', '/depannage', '/fonctionnalites']);

test('les commandes du robot d’exemple existent dans le SDK', () => {
	const example = read(join(REPO, 'sdk', 'python', 'examples', 'starter_bot.py'));
	for (const span of STARTER) assert.ok(example.includes(`"${span.slice(1)}"`), `${span} est absent de starter_bot.py`);
});

test('chaque commande slash citée existe dans Nex', () => {
	const commands = new Set(nex.commands.map((command) => command.name));
	const roots = new Set(nex.roots.map((root) => `/${root.name}`));
	const prefixes = new Set();
	for (const name of commands) {
		const words = name.split(' ');
		for (let size = 1; size <= words.length; size += 1) prefixes.add(words.slice(0, size).join(' '));
	}
	const problems = [];
	let seen = 0;
	const files = walk(join(SITE, 'src'), (path) => /\.(md|ts|svelte)$/.test(path));
	for (const file of files) {
		for (const match of read(file).matchAll(/`(\/[a-z][a-z-]*(?: [a-z][a-z-]*)*)`/g)) {
			const span = match[1];
			if (PATHS.has(span) || STARTER.has(span)) continue;
			seen += 1;
			if (!prefixes.has(span) && !roots.has(span)) problems.push(`${relative(SITE, file)}: ${span}`);
		}
	}
	assert.ok(seen > 30, `seulement ${seen} commandes citées`);
	assert.deepEqual(problems, []);
});

test('le relevé des commandes correspond au code de Nex', () => {
	const cogs = walk(join(REPO, 'bots', 'nex-rcord', 'nex_rcord'), (path) => path.endsWith('.py'))
		.map(read)
		.join('\n');
	const missing = nex.roots.map((root) => root.name).filter((name) => !new RegExp(`["']${name}["']`).test(cogs));
	assert.deepEqual(missing, []);
	assert.equal(nex.commands.length, 176);
	assert.equal(nex.roots.length, 32);
});

test('aucun emoji dans les sources du site', () => {
	const emoji = /[\u{1F000}-\u{1FAFF}\u{2600}-\u{27BF}\u{FE0F}\u{2B50}\u{2B06}]/u;
	const offenders = sources()
		.filter((file) => emoji.test(read(file)))
		.map((file) => relative(SITE, file));
	assert.deepEqual(offenders, []);
});

test('aucun commentaire ni bouchon dans le code du site', () => {
	const files = [
		...walk(join(SITE, 'src'), (path) => /\.(ts|svelte|css|html)$/.test(path)),
		...walk(join(SITE, 'scripts'), (path) => path.endsWith('.mjs')),
		...walk(join(SITE, 'tests'), (path) => path.endsWith('.mjs')),
		...walk(join(SITE, 'public'), (path) => /\.(js|svg)$/.test(path)),
		join(SITE, 'vite.config.ts')
	];
	const offenders = [];
	for (const file of files) {
		read(file)
			.split(/\r?\n/)
			.forEach((line, index) => {
				const trimmed = line.trim();
				const comment = ['//', '/*', '* ', '<!--'].some((mark) => trimmed.startsWith(mark));
				if (comment || MARKS.some((mark) => trimmed.includes(mark))) {
					offenders.push(`${relative(SITE, file)}:${index + 1}: ${trimmed.slice(0, 80)}`);
				}
			});
	}
	assert.deepEqual(offenders, []);
});

test('les adresses du dépôt viennent de siteConfig', () => {
	const config = read(join(SITE, 'src', 'lib', 'siteConfig.ts'));
	assert.match(config, /repoUrl: 'https:\/\/github\.com\/paulmacur\/reverse-discord'/);
	assert.match(config, /releasesUrl: 'https:\/\/github\.com\/paulmacur\/reverse-discord\/releases\/latest'/);
	assert.match(config, /cloneUrl: 'https:\/\/github\.com\/paulmacur\/reverse-discord\.git'/);
	const stray = walk(join(SITE, 'src'), (path) => /\.(svelte|ts)$/.test(path) && !path.endsWith('siteConfig.ts'))
		.filter((file) => /github\.com\/paulmacur/.test(read(file)))
		.map((file) => relative(SITE, file));
	assert.deepEqual(stray, []);
});
