import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const SITE = resolve(fileURLToPath(new URL('..', import.meta.url)));
export const REPO = resolve(SITE, '..', '..');
export const DIST = join(SITE, 'dist');

const SKIPPED = new Set(['node_modules', 'target', '__pycache__', '.git', '.svelte-kit', 'dist', '.venv', 'graphify-out']);

export function walk(root, accept) {
	const found = [];
	const visit = (folder) => {
		for (const name of readdirSync(folder)) {
			if (SKIPPED.has(name)) continue;
			const path = join(folder, name);
			const info = statSync(path);
			if (info.isDirectory()) visit(path);
			else if (accept(path)) found.push(path);
		}
	};
	visit(root);
	return found;
}

export function walkDist(accept) {
	const found = [];
	const visit = (folder) => {
		for (const name of readdirSync(folder)) {
			const path = join(folder, name);
			if (statSync(path).isDirectory()) visit(path);
			else if (accept(path)) found.push(path);
		}
	};
	visit(DIST);
	return found;
}

export function read(path) {
	return readFileSync(path, 'utf8');
}

export function sources() {
	return walk(join(SITE, 'src'), (path) => /\.(md|ts|svelte|json|css|html)$/.test(path));
}
