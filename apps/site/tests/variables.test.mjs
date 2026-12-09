import assert from 'node:assert/strict';
import { join, relative } from 'node:path';
import { test } from 'node:test';
import { DIST, REPO, SITE, read, sources, walk, walkDist } from './helpers.mjs';

const TOKEN = /\b(?:RCORD|NEX)_[A-Z0-9_]+/g;
const CODE = /\.(rs|toml|sh|ps1|py|service|timer|example|yml|yaml|conf|ts|mjs|json|md|txt)$|Caddyfile$|Dockerfile$/;

function known() {
	const roots = ['deploy', 'crates', 'tools/scripts', 'bots/nex-rcord', 'apps/desktop/src-tauri/src', 'sdk'];
	const names = new Set();
	for (const root of roots) {
		for (const file of walk(join(REPO, root), (path) => CODE.test(path))) {
			for (const match of read(file).matchAll(TOKEN)) names.add(match[0]);
		}
	}
	for (const match of read(join(REPO, '.env.example')).matchAll(TOKEN)) names.add(match[0]);
	return names;
}

function unknown(text, names) {
	const missing = new Set();
	for (const match of text.matchAll(TOKEN)) {
		const name = match[0];
		if (name.endsWith('_')) {
			if (![...names].some((candidate) => candidate.startsWith(name))) missing.add(`${name}*`);
		} else if (!names.has(name)) missing.add(name);
	}
	return [...missing];
}

test('chaque variable RCORD_* et NEX_* documentée existe dans le dépôt', () => {
	const names = known();
	assert.ok(names.size > 80, `seulement ${names.size} variables trouvées dans le dépôt`);
	const problems = [];
	let seen = 0;
	for (const file of sources()) {
		const text = read(file);
		seen += [...text.matchAll(TOKEN)].length;
		for (const name of unknown(text, names)) problems.push(`${relative(SITE, file)}: ${name}`);
	}
	assert.ok(seen > 500, `seulement ${seen} mentions de variables dans les sources`);
	assert.deepEqual(problems, []);
});

test('les pages construites ne citent aucune variable inconnue', () => {
	const names = known();
	const problems = [];
	for (const file of walkDist((path) => /\.(html|json)$/.test(path))) {
		for (const name of unknown(read(file), names)) problems.push(`${relative(DIST, file)}: ${name}`);
	}
	assert.deepEqual([...new Set(problems)], []);
});

test('chaque variable de deploy/rcord.env.example est dans la référence', () => {
	const example = read(join(REPO, 'deploy', 'rcord.env.example'));
	const declared = new Set();
	for (const line of example.split(/\r?\n/)) {
		const match = /^#?\s*([A-Z][A-Z0-9_]+)=/.exec(line);
		if (match) declared.add(match[1]);
	}
	assert.ok(declared.size >= 50, `seulement ${declared.size} variables lues dans le modèle`);
	const reference = read(join(SITE, 'src', 'content', 'env.ts'));
	const documented = new Set([...reference.matchAll(/name: '([A-Z0-9_]+)'/g)].map((match) => match[1]));
	assert.deepEqual([...declared].filter((name) => !documented.has(name)), []);
});

test('chaque variable de la référence existe dans le dépôt', () => {
	const names = known();
	for (const file of ['env.ts', 'nex-env.ts']) {
		const text = read(join(SITE, 'src', 'content', file));
		const documented = [...text.matchAll(/name: '([A-Z0-9_]+)'/g)].map((match) => match[1]);
		assert.ok(documented.length > 20, `${file}: seulement ${documented.length} variables`);
		const extra = new Set(['DATABASE_URL', 'RUST_LOG']);
		assert.deepEqual(documented.filter((name) => !names.has(name) && !extra.has(name)), []);
	}
	for (const name of ['DATABASE_URL', 'RUST_LOG']) {
		const hits = walk(join(REPO, 'crates'), (path) => path.endsWith('.rs')).some((file) => read(file).includes(name));
		const deployed = walk(join(REPO, 'deploy'), () => true).some((file) => read(file).includes(name));
		assert.ok(hits || deployed, `${name} est introuvable dans crates/ et deploy/`);
	}
});
