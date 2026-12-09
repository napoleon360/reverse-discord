import { createReadStream, existsSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join, normalize, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const TYPES = {
	'.html': 'text/html; charset=utf-8',
	'.js': 'text/javascript; charset=utf-8',
	'.mjs': 'text/javascript; charset=utf-8',
	'.css': 'text/css; charset=utf-8',
	'.json': 'application/json; charset=utf-8',
	'.svg': 'image/svg+xml',
	'.png': 'image/png',
	'.webp': 'image/webp',
	'.woff2': 'font/woff2',
	'.txt': 'text/plain; charset=utf-8',
	'.xml': 'application/xml; charset=utf-8'
};

function option(name, fallback) {
	const index = process.argv.indexOf(`--${name}`);
	const value = index === -1 ? undefined : process.argv[index + 1];
	return value ?? fallback;
}

function isFile(path) {
	return existsSync(path) && statSync(path).isFile();
}

export function locate(folder, pathname) {
	const root = resolve(folder);
	const safe = normalize(decodeURIComponent(pathname)).replace(/^([/\\])+/, '');
	const target = resolve(root, safe);
	if (target !== root && !target.startsWith(root + sep)) return null;
	if (isFile(target)) return target;
	if (isFile(`${target}.html`)) return `${target}.html`;
	if (isFile(join(target, 'index.html'))) return join(target, 'index.html');
	return null;
}

export function serve({ root, base, port, host }) {
	const prefix = base.replace(/\/+$/, '');
	const server = createServer((request, response) => {
		const url = new URL(request.url ?? '/', 'http://localhost');
		let pathname = url.pathname;
		if (prefix !== '') {
			if (pathname !== prefix && !pathname.startsWith(`${prefix}/`)) {
				response.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' });
				response.end('Hors du chemin de base.');
				return;
			}
			pathname = pathname.slice(prefix.length) || '/';
		}
		const found = locate(root, pathname);
		const file = found ?? join(root, '404.html');
		if (!isFile(file)) {
			response.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' });
			response.end('Introuvable.');
			return;
		}
		response.writeHead(found ? 200 : 404, {
			'content-type': TYPES[extname(file)] ?? 'application/octet-stream',
			'cache-control': 'no-store',
			'x-content-type-options': 'nosniff'
		});
		createReadStream(file).pipe(response);
	});
	return new Promise((done) => server.listen(port, host, () => done(server)));
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	const root = resolve(fileURLToPath(new URL('../dist', import.meta.url)));
	const base = option('base', process.env.SITE_BASE ?? '/');
	const port = Number(option('port', '4173'));
	const host = option('host', '127.0.0.1');
	await serve({ root, base, port, host });
	console.log(`rcord site: http://${host}:${port}${base.replace(/\/+$/, '')}/`);
}
