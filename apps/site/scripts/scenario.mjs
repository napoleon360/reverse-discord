import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer-core';
import { serve } from './serve.mjs';

const require = createRequire(import.meta.url);
const axeSource = readFileSync(require.resolve('axe-core/axe.min.js'), 'utf8');

function option(name, fallback) {
	const index = process.argv.indexOf(`--${name}`);
	const value = index === -1 ? undefined : process.argv[index + 1];
	return value ?? fallback;
}

const ROOT = resolve(fileURLToPath(new URL('../dist', import.meta.url)));
const OUT = resolve(option('out', fileURLToPath(new URL('../.captures', import.meta.url))));
const BASE = (process.env.SITE_BASE ?? '/').replace(/\/+$/, '');
const PORT = Number(option('port', '4317'));
const QUICK = process.argv.includes('--quick');
const ONLY = option('only', '')
	.split(',')
	.filter(Boolean);
const ORIGIN = `http://127.0.0.1:${PORT}`;
const HOME = `${ORIGIN}${BASE}`;

const CHROME = [
	process.env.CHROME_PATH,
	'C:/Program Files/Google/Chrome/Application/chrome.exe',
	'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
	'/usr/bin/google-chrome',
	'/usr/bin/chromium',
	'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
].find((path) => path && existsSync(path));

const VIEWPORTS = [
	{ name: '1440', width: 1440, height: 900, mobile: false },
	{ name: '1280', width: 1280, height: 720, mobile: false },
	{ name: '390', width: 390, height: 844, mobile: true }
];
const THEMES = ['dark', 'light'];
const KEY_PAGES = ['/', '/download', '/guides', '/guides/oauth-spotify', '/guides/nex', '/guides/variables', '/fonctionnalites', '/fonctionnalites/messagerie', '/securite', '/depannage', '/faq'];

const report = { ok: 0, failed: [], info: [] };
const problems = [];
let expected404 = 0;
let auditing = 0;

function ok(label) {
	report.ok += 1;
	console.log(`OK    ${label}`);
}

function fail(label, detail = '') {
	report.failed.push(`${label}${detail ? ` : ${detail}` : ''}`);
	console.log(`ECHEC ${label}${detail ? ` : ${detail}` : ''}`);
}

function check(condition, label, detail = '') {
	if (condition) ok(label);
	else fail(label, detail);
}

function info(text) {
	report.info.push(text);
	console.log(`INFO  ${text}`);
}

const wait = (ms) => new Promise((done) => setTimeout(done, ms));

async function open(context, viewport, theme, extra = {}) {
	const page = await context.newPage();
	await page.setViewport({ width: viewport.width, height: viewport.height, deviceScaleFactor: 1, isMobile: viewport.mobile, hasTouch: viewport.mobile });
	if (extra.reduced) await page.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'reduce' }]);
	await page.evaluateOnNewDocument((value) => {
		if (value) {
			try {
				localStorage.setItem('rcord-site-theme', value);
			} catch {
				window.__storage = 'refused';
			}
		}
		window.__csp = [];
		document.addEventListener('securitypolicyviolation', (event) => {
			if (event.sourceFile === 'pptr') return;
			window.__csp.push(`${event.violatedDirective} ${event.blockedURI} ${event.sourceFile ?? ''}`);
		});
	}, theme);
	page.on('console', (message) => {
		if (message.type() !== 'error') return;
		const text = message.text();
		if (expected404 > 0 && /404/.test(text)) return;
		if (auditing > 0 && /Content Security Policy/.test(text)) return;
		problems.push(`console: ${text} (${page.url()})`);
	});
	page.on('pageerror', (error) => problems.push(`exception: ${error.message} (${page.url()})`));
	page.on('requestfailed', (request) => {
		if (extra.scriptless && request.resourceType() === 'script' && request.failure()?.errorText === 'csp') return;
		problems.push(`requête échouée: ${request.url()} ${request.failure()?.errorText ?? ''}`);
	});
	page.on('request', (request) => {
		const url = request.url();
		if (url.startsWith('data:') || url.startsWith('blob:') || url.startsWith('about:')) return;
		if (!url.startsWith(ORIGIN)) problems.push(`requête externe: ${url}`);
	});
	page.on('response', (response) => {
		if (response.status() < 400) return;
		if (expected404 > 0 && response.status() === 404) return;
		problems.push(`réponse ${response.status()}: ${response.url()}`);
	});
	return page;
}

async function go(page, path) {
	await page.goto(`${HOME}${path === '/' ? '/' : path}`, { waitUntil: 'networkidle0' });
}

async function settle(page) {
	await page.evaluate(async () => {
		await document.fonts.ready;
		const step = Math.max(200, Math.round(innerHeight * 0.7));
		for (let y = 0; y < document.documentElement.scrollHeight; y += step) {
			scrollTo({ top: y, behavior: 'instant' });
			await new Promise((done) => setTimeout(done, 35));
		}
		scrollTo({ top: 0, behavior: 'instant' });
		await new Promise((done) => setTimeout(done, 1100));
	});
}

async function csp(page) {
	return page.evaluate(() => window.__csp ?? []);
}

async function overflow(page) {
	return page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
}

async function axe(page) {
	auditing += 1;
	await page.evaluate(axeSource);
	const violations = await page.evaluate(async () => {
		const result = await window.axe.run(document, { resultTypes: ['violations'] });
		return result.violations
			.filter((entry) => entry.impact === 'critical' || entry.impact === 'serious')
			.map((entry) => `${entry.id} (${entry.impact}) ${entry.nodes.map((node) => node.target.join(' ')).join(', ')}`);
	});
	auditing -= 1;
	return violations;
}

async function shot(page, name, selector) {
	const path = join(OUT, `${name}.png`);
	if (selector) {
		const element = await page.$(selector);
		if (!element) {
			fail(`capture ${name}`, `${selector} introuvable`);
			return;
		}
		await page.evaluate((target) => document.querySelector(target)?.scrollIntoView({ block: 'center', behavior: 'instant' }), selector);
		await wait(500);
		await element.screenshot({ path });
	} else {
		await page.screenshot({ path });
	}
}

async function fill(page, selector, value) {
	await page.focus(selector);
	await page.keyboard.down('Control');
	await page.keyboard.press('a');
	await page.keyboard.up('Control');
	await page.keyboard.press('Backspace');
	await page.type(selector, value);
}

async function text(page, selector) {
	return page.$eval(selector, (node) => node.textContent?.trim() ?? '');
}

async function matrix(browser) {
	for (const theme of THEMES) {
		for (const viewport of VIEWPORTS) {
			const context = await browser.createBrowserContext();
			const page = await open(context, viewport, theme);
			for (const path of KEY_PAGES) {
				const tag = `${theme} ${viewport.name} ${path}`;
				await go(page, path);
				await settle(page);
				const applied = await page.evaluate(() => document.documentElement.dataset.theme);
				const extra = await overflow(page);
				const violations = await axe(page);
				const blocked = await csp(page);
				check(applied === theme && extra <= 0 && violations.length === 0 && blocked.length === 0, `page ${tag}`, [applied !== theme ? `thème ${applied}` : '', extra > 0 ? `débordement ${extra}px` : '', ...violations, ...blocked].filter(Boolean).join(' | '));
				const slug = path === '/' ? 'accueil' : path.slice(1).replaceAll('/', '-');
				if (path === '/') {
					await shot(page, `${theme}-${viewport.name}-hero`);
					await shot(page, `${theme}-${viewport.name}-architecture`, '[data-testid="architecture"]');
					if (viewport.name === '1440') await page.screenshot({ path: join(OUT, `${theme}-1440-accueil-entier.png`), fullPage: true });
				}
				if (path === '/download') {
					await shot(page, `${theme}-${viewport.name}-${slug}`);
					if (viewport.name !== '1280') await shot(page, `${theme}-${viewport.name}-calculateur`, '[data-testid="calculator"]');
				}
				if (path === '/guides/oauth-spotify' || path === '/guides/nex') await shot(page, `${theme}-${viewport.name}-${slug}`);
				if (path === '/guides/variables') await shot(page, `${theme}-${viewport.name}-generateur`, '[data-testid="env-generator"]');
				if (viewport.name === '1440' && theme === 'light' && ['/securite', '/depannage', '/faq', '/guides', '/fonctionnalites'].includes(path)) await shot(page, `${theme}-1440-${slug}`);
			}
			await context.close();
		}
	}
}

async function everyPage(browser, pages) {
	for (const [theme, viewport] of [
		['dark', VIEWPORTS[2]],
		['light', VIEWPORTS[0]]
	]) {
		const context = await browser.createBrowserContext();
		const page = await open(context, viewport, theme);
		const bad = [];
		for (const path of pages) {
			await go(page, path);
			await settle(page);
			const extra = await overflow(page);
			const violations = await axe(page);
			const blocked = await csp(page);
			if (extra > 0 || violations.length > 0 || blocked.length > 0) bad.push(`${path}: ${[extra > 0 ? `débordement ${extra}px` : '', ...violations, ...blocked].filter(Boolean).join(' | ')}`);
		}
		check(bad.length === 0, `les ${pages.length} pages en ${theme} ${viewport.name} : ni débordement, ni défaut axe, ni violation CSP`, bad.join(' || '));
		await context.close();
	}
}

async function interactions(browser) {
	const context = await browser.createBrowserContext();
	await context.overridePermissions(ORIGIN, ['clipboard-read', 'clipboard-write', 'clipboard-sanitized-write']);
	const page = await open(context, VIEWPORTS[0], 'dark');
	const clipboard = async () => (await page.evaluate(() => navigator.clipboard.readText())).replaceAll('\r\n', '\n');

	await go(page, '/');
	await settle(page);
	for (const view of ['voice', 'games', 'secure', 'chat']) {
		await page.click(`[data-testid="demo-${view}"]`);
		await wait(350);
		const state = await page.evaluate((id) => ({ view: document.querySelector('#demo-panel')?.getAttribute('data-view'), selected: document.querySelector(`[data-testid="demo-${id}"]`)?.getAttribute('aria-selected') }), view);
		check(state.view === view && state.selected === 'true', `démonstrateur : vue ${view}`, JSON.stringify(state));
		if (view !== 'chat') await shot(page, `dark-1440-demo-${view}`, '[data-testid="demonstrator"]');
		if (view === 'secure') {
			await page.click('[data-testid="demo-passkey"]');
			await wait(600);
			check((await text(page, '.hello-text')) === 'Passkey vérifiée', 'démonstrateur : la passkey simulée se valide');
			await shot(page, 'dark-1440-demo-passkey', '[data-testid="demonstrator"]');
		}
	}
	await page.focus('[data-testid="demo-chat"]');
	await page.keyboard.press('ArrowRight');
	await wait(200);
	check((await page.$eval('#demo-panel', (node) => node.getAttribute('data-view'))) === 'voice', 'démonstrateur : flèche droite au clavier');
	const pill = await page.evaluate(() => {
		const bar = document.querySelector('[data-testid="demonstrator"] [data-slider]');
		return bar ? { width: bar.getBoundingClientRect().width, transform: getComputedStyle(bar).transform } : null;
	});
	check(Boolean(pill) && pill.width > 40 && pill.transform !== 'none', 'démonstrateur : l’indicateur glissant suit l’onglet actif', JSON.stringify(pill));

	const expectedNodes = { client: 'Client', caddy: 'Caddy', server: 'rcord-server', voice: 'rcord-voice + TURN', nex: 'Bot Nex', smtp: 'Relais SMTP', oauth: 'Fournisseurs OAuth', stockfish: 'Stockfish' };
	await page.evaluate(() => document.querySelector('[data-testid="architecture"]')?.scrollIntoView({ block: 'center', behavior: 'instant' }));
	await wait(1600);
	for (const [id, name] of Object.entries(expectedNodes)) {
		await page.click(`[data-testid="arch-${id}"]`);
		await wait(250);
		const state = await page.evaluate(() => ({
			title: document.querySelector('[data-testid="arch-detail"] h3')?.firstChild?.textContent?.trim(),
			lit: document.querySelectorAll('[data-testid="architecture"] .link.on').length,
			vars: [...document.querySelectorAll('[data-testid="arch-detail"] .vars a')].map((node) => node.getAttribute('href')),
			guide: document.querySelector('[data-testid="arch-detail"] a.guide')?.getAttribute('href')
		}));
		check(state.title === name && state.lit >= 1 && state.vars.length >= 1 && Boolean(state.guide), `schéma : ${name} (${state.lit} flux allumés, ${state.vars.length} variables)`, JSON.stringify(state));
	}
	const traced = await page.evaluate(() => {
		const path = document.querySelector('[data-testid="architecture"] .base');
		return { armed: document.querySelector('[data-testid="architecture"]')?.classList.contains('traced'), offset: path ? getComputedStyle(path).strokeDashoffset : '' };
	});
	check(traced.armed === true && parseFloat(traced.offset) === 0, 'schéma : les liaisons sont tracées à l’entrée dans l’écran', JSON.stringify(traced));
	await page.click('[data-testid="arch-oauth"]');
	await wait(300);
	await shot(page, 'dark-1440-architecture-oauth', '[data-testid="architecture"]');

	await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' }));
	await wait(200);
	await page.click('[data-testid="cta-guides"]');
	await page.waitForFunction((base) => location.pathname === `${base}/guides`, {}, BASE);
	const titled = await page
		.waitForFunction(() => document.title.startsWith('Guides serveur'), { timeout: 4000 })
		.then(() => true)
		.catch(() => false);
	check(titled, 'navigation côté client vers Guides serveur, titre à jour', await page.title());

	await go(page, '/guides/oauth-spotify');
	await settle(page);
	const before = await page.$$eval('[data-dyn="origin"]', (nodes) => nodes.map((node) => node.textContent));
	check(before.length >= 2 && before.every((value) => value === 'https://chat.exemple.fr'), `domaine : ${before.length} valeurs dynamiques sur l’exemple au départ`);
	await fill(page, '[data-testid="domain-input"]', 'https://rcord.maison.example');
	await wait(150);
	const after = await page.evaluate(() => ({
		values: [...document.querySelectorAll('[data-dyn="origin"]')].map((node) => node.textContent),
		flashed: document.querySelectorAll('[data-dyn].flash').length,
		callback: [...document.querySelectorAll('.prose code, .prose pre')].some((node) => node.textContent?.includes('https://rcord.maison.example/api/v1/connections/spotify/callback'))
	}));
	check(after.values.every((value) => value === 'https://rcord.maison.example') && after.flashed >= 1 && after.callback, 'domaine : les adresses de retour suivent la saisie, avec un flash', JSON.stringify(after).slice(0, 300));
	await shot(page, 'dark-1440-domaine-en-direct');
	await go(page, '/guides/caddy-https');
	await settle(page);
	const caddy = await page.evaluate(() => ({
		hosts: [...document.querySelectorAll('[data-dyn="host"]')].map((node) => node.textContent),
		input: document.querySelector('[data-testid="domain-input"]')?.value
	}));
	check(caddy.hosts.length >= 1 && caddy.hosts.every((value) => value === 'rcord.maison.example') && caddy.input === 'https://rcord.maison.example', 'domaine : mémorisé d’une page à l’autre, Caddyfile à jour', JSON.stringify(caddy));
	await go(page, '/guides/passkeys-qr');
	await settle(page);
	const rp = await page.$$eval('[data-dyn="host"]', (nodes) => nodes.map((node) => node.textContent));
	check(rp.length >= 1 && rp.every((value) => value === 'rcord.maison.example'), 'domaine : identifiant WebAuthn (RP ID) à jour');
	await fill(page, '[data-testid="domain-input"]', 'http://exemple.fr');
	await wait(150);
	const invalid = await page.evaluate(() => ({ aria: document.querySelector('[data-testid="domain-input"]')?.getAttribute('aria-invalid'), state: document.querySelector('#domain-state')?.textContent?.trim(), host: document.querySelector('[data-dyn="host"]')?.textContent }));
	check(invalid.aria === 'true' && invalid.state.length > 10 && invalid.host === 'rcord.maison.example', 'domaine : une adresse http publique est refusée avec un message', JSON.stringify(invalid));

	await go(page, '/guides/variables');
	await settle(page);
	await fill(page, '[data-testid="domain-input"]', 'https://rcord.maison.example');
	await page.click('[data-testid="profile-pi"]');
	await wait(200);
	const pi = await text(page, '[data-testid="env-output"]');
	check(pi.includes('RCORD_PUBLIC_URL=https://rcord.maison.example') && pi.includes('RCORD_PUBLIC_HOST=rcord.maison.example') && pi.includes('RCORD_ENV=production'), 'générateur : profil Raspberry Pi 4 avec le domaine saisi');
	await page.click('[data-testid="profile-complet"]');
	await wait(200);
	const full = await text(page, '[data-testid="env-output"]');
	check(full.includes('RCORD_SMTP_HOST=') && full.includes('RCORD_OAUTH_SPOTIFY_CLIENT_ID=') && full.includes('https://rcord.maison.example/api/v1/connections/spotify/callback'), 'générateur : profil complet avec SMTP, OAuth et adresses de retour');
	await page.click('[data-testid="module-smtp"]');
	await wait(200);
	check(!(await text(page, '[data-testid="env-output"]')).includes('RCORD_SMTP_HOST='), 'générateur : décocher SMTP retire ses lignes');
	await page.click('[data-testid="module-smtp"]');
	await wait(150);
	const secret = /RCORD_PROXY_SECRET=([0-9a-f]{64})/.exec(await text(page, '[data-testid="env-output"]'));
	check(Boolean(secret), 'générateur : secrets de 64 caractères hexadécimaux tirés dans le navigateur');
	await page.bringToFront();
	await page.click('[data-testid="env-copy"]');
	await wait(250);
	const copied = await clipboard();
	check(copied.includes('RCORD_PUBLIC_URL=https://rcord.maison.example') && copied.includes(secret?.[1] ?? 'absent'), 'générateur : Copier place le fichier dans le presse-papiers');
	await page.evaluate(() => {
		window.__downloads = [];
		window.__blobs = new Map();
		const create = URL.createObjectURL.bind(URL);
		URL.createObjectURL = (blob) => {
			const url = create(blob);
			window.__blobs.set(url, blob);
			return url;
		};
		const original = HTMLAnchorElement.prototype.click;
		HTMLAnchorElement.prototype.click = function click() {
			if (this.download) window.__downloads.push({ name: this.download, href: this.href });
			original.call(this);
		};
	});
	await page.click('[data-testid="env-download"]');
	await wait(200);
	const saved = await page.evaluate(async () => {
		const entry = window.__downloads[0];
		if (!entry) return null;
		const body = (await window.__blobs.get(entry.href)?.text()) ?? '';
		return { name: entry.name, size: body.length, first: body.split('\n')[0] };
	});
	check(saved?.name === 'rcord.env' && saved.size > 800, 'générateur : Télécharger produit rcord.env', JSON.stringify(saved));
	await shot(page, 'dark-1440-generateur-complet', '[data-testid="env-generator"]');
	await page.type('[data-testid="env-filter"]', 'TURN');
	await wait(200);
	const filtered = await page.evaluate(() => document.querySelectorAll('[aria-label="Référence des variables"] tbody tr').length);
	check(filtered >= 2 && filtered <= 12, `référence : le filtre « TURN » garde ${filtered} variables`);

	await go(page, '/guides/caddy-https');
	await settle(page);
	await page.bringToFront();
	const firstCode = await page.$eval('figure.code pre', (node) => node.textContent ?? '');
	await page.click('figure.code button.copy');
	await wait(250);
	const morph = await page.$eval('figure.code button.copy', (node) => node.classList.contains('copied'));
	check(morph && (await clipboard()).trim() === firstCode.replaceAll('\r\n', '\n').trim(), 'bloc de code : Copier remplit le presse-papiers et passe à la coche');
	await shot(page, 'dark-1440-copie', 'figure.code');
	const spy = await page.evaluate(async () => {
		const links = [...document.querySelectorAll('.toc a')];
		scrollTo({ top: document.documentElement.scrollHeight * 0.6, behavior: 'instant' });
		await new Promise((done) => setTimeout(done, 400));
		const bar = document.querySelector('.progress span');
		return { count: links.length, active: document.querySelector('.toc a[aria-current="location"]')?.textContent, first: links[0]?.textContent, progress: bar ? getComputedStyle(bar).transform : '' };
	});
	check(spy.count >= 4 && Boolean(spy.active) && spy.active !== spy.first && /matrix\(0\.[3-9]/.test(spy.progress), 'guide : sommaire actif et barre de progression suivent le défilement', JSON.stringify(spy));
	await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' }));
	await page.click('.sidebar button.collapse');
	await wait(350);
	const collapsed = await page.evaluate(() => ({ hidden: document.querySelector('#doc-nav')?.hidden, stored: localStorage.getItem('rcord-site-sidebar') }));
	check(collapsed.hidden === true && collapsed.stored !== null, 'guide : la barre latérale se replie et s’en souvient', JSON.stringify(collapsed));
	await page.click('.sidebar button.collapse');
	const pager = await page.$eval('.pager a.next', (node) => node.getAttribute('href'));
	check(Boolean(pager) && pager.includes('/guides/'), 'guide : pagination Suivant présente');

	for (const [query, expected] of [
		['Spotify', '/guides/oauth-spotify'],
		['Nex', '/guides/nex'],
		['SMTP', '/guides/smtp'],
		['Stockfish', '/guides/stockfish']
	]) {
		await page.keyboard.down('Control');
		await page.keyboard.press('k');
		await page.keyboard.up('Control');
		await page.waitForSelector('[data-testid="palette"][open]');
		await page.type('[data-testid="palette-input"]', query);
		await page.waitForFunction(() => document.querySelectorAll('#palette-results [role="option"]').length > 0);
		await wait(250);
		const found = await page.evaluate(() => ({
			count: document.querySelectorAll('#palette-results [role="option"]').length,
			groups: [...document.querySelectorAll('#palette-results .group')].map((node) => node.textContent?.trim()),
			hrefs: [...document.querySelectorAll('#palette-results [role="option"]')].map((node) => node.getAttribute('href')),
			marks: document.querySelectorAll('#palette-results mark').length
		}));
		check(found.count >= 3 && found.groups.length >= 2 && found.marks >= 1 && found.hrefs.some((href) => href?.startsWith(`${BASE}${expected}`)), `recherche « ${query} » : ${found.count} résultats en ${found.groups.length} groupes`, JSON.stringify(found).slice(0, 400));
		if (query === 'Spotify') await shot(page, 'dark-1440-recherche-spotify');
		if (query === 'Stockfish') {
			await page.keyboard.press('ArrowDown');
			await page.keyboard.press('ArrowUp');
			await page.keyboard.press('Enter');
			await page.waitForFunction((base) => location.pathname.startsWith(`${base}/guides/stockfish`), {}, BASE);
			ok('recherche : Entrée ouvre le premier résultat au clavier');
			await wait(900);
		} else {
			await page.keyboard.press('Escape');
			await page.waitForFunction(() => !document.querySelector('[data-testid="palette"]')?.open);
		}
	}
	await page.click('[data-testid="search-open"]');
	await page.waitForSelector('[data-testid="palette"][open]');
	await page.type('[data-testid="palette-input"]', 'RCORD_TURN_SECRET');
	await page.waitForFunction(() => document.querySelectorAll('#palette-results [role="option"]').length > 0);
	const variable = await page.$eval('#palette-results [role="option"]', (node) => node.getAttribute('href'));
	check(variable === `${BASE}/guides/variables#var-RCORD_TURN_SECRET`, 'recherche : une variable mène à sa ligne de la référence', String(variable));
	await page.$eval('[data-testid="palette-input"]', (node) => {
		node.value = '';
		node.dispatchEvent(new Event('input', { bubbles: true }));
	});
	await page.type('[data-testid="palette-input"]', '40030');
	await page.waitForFunction(() => document.querySelectorAll('#palette-results [role="option"]').length > 0);
	ok('recherche : un code d’erreur (40030) a des résultats');
	await page.$eval('[data-testid="palette-input"]', (node) => {
		node.value = '';
		node.dispatchEvent(new Event('input', { bubbles: true }));
	});
	await page.type('[data-testid="palette-input"]', '/music play');
	await page.waitForFunction(() => [...document.querySelectorAll('#palette-results [role="option"]')].some((node) => node.getAttribute('href')?.includes('/guides/nex-commandes#cmd-')));
	ok('recherche : une commande de Nex mène à sa fiche');
	await page.keyboard.press('Escape');

	await go(page, '/download');
	await settle(page);
	check((await page.$eval('[data-testid="os-detected"]', (node) => node.getAttribute('data-os'))) === 'windows', 'téléchargement : Windows détecté');
	const release = await page.$eval('[data-testid="download-exe"]', (node) => node.getAttribute('href'));
	check(release === 'https://github.com/paulmacur/reverse-discord/releases/latest', 'téléchargement : le bouton pointe sur releases/latest');
	for (const tab of ['pi', 'linux', 'sources', 'docker']) {
		await page.click(`[data-testid="deploy-${tab}"]`);
		await wait(300);
		const panel = await text(page, '#panel-deploy');
		const marker = { pi: 'deploy-pi.sh', linux: 'cargo build --release', sources: 'run-local.ps1', docker: 'docker compose' }[tab];
		check(panel.includes(marker), `téléchargement : onglet ${tab}`);
	}
	const range = async (id, value) =>
		page.$eval(
			`[data-testid="${id}"]`,
			(node, next) => {
				node.value = String(next);
				node.dispatchEvent(new Event('input', { bubbles: true }));
			},
			value
		);
	const readCalc = async () => {
		await wait(650);
		return page.evaluate(() => ({
			ram: document.querySelector('[data-testid="calc-ram"]')?.textContent,
			cpu: document.querySelector('[data-testid="calc-cpu"]')?.textContent,
			uplink: document.querySelector('[data-testid="calc-uplink"]')?.textContent,
			tone: document.querySelector('[data-testid="calc-verdict"]')?.getAttribute('data-tone')
		}));
	};
	const base = await readCalc();
	check(base.tone === 'pi' && Number(base.ram) > 400, `calculateur : charge par défaut, Raspberry Pi 4 (${base.ram} Mio, ${base.uplink} Mbit/s)`, JSON.stringify(base));
	await range('calc-users', 300);
	const heavy = await readCalc();
	check(heavy.tone === 'vps' && Number(heavy.ram) > Number(base.ram), `calculateur : 300 membres, serveur x86_64 conseillé (${heavy.ram} Mio)`, JSON.stringify(heavy));
	await range('calc-users', 60);
	await range('calc-voice', 6);
	await range('calc-shares', 1);
	const stream = await readCalc();
	check(stream.tone === 'warn' && stream.uplink === '30,5', `calculateur : un partage 1080p pour 5 spectateurs, débit montant ${stream.uplink} Mbit/s signalé`, JSON.stringify(stream));
	await range('calc-shares', 2);
	const double = await readCalc();
	check(double.tone === 'vps' && double.uplink === '60,5', `calculateur : deux partages 1080p dépassent la cible du Pi (${double.uplink} Mbit/s)`, JSON.stringify(double));
	await shot(page, 'dark-1440-calculateur-charge', '[data-testid="calculator"]');

	await go(page, '/faq');
	await settle(page);
	await page.click('.faq details summary');
	await wait(300);
	check(await page.$eval('.faq details', (node) => node.open), 'FAQ : une question s’ouvre');
	await go(page, '/depannage');
	await settle(page);
	const allTroubles = await text(page, '[data-testid="trouble-count"]');
	await page.type('[data-testid="trouble-filter"]', '403');
	await wait(200);
	const someTroubles = await text(page, '[data-testid="trouble-count"]');
	check(allTroubles !== someTroubles && /^\d+ fiche/.test(someTroubles), `dépannage : le filtre « 403 » passe de « ${allTroubles} » à « ${someTroubles} »`);
	await go(page, '/guides/nex-commandes');
	await settle(page);
	await page.type('[data-testid="nex-filter"]', 'music');
	await wait(250);
	const nexCount = await text(page, '[data-testid="nex-count"]');
	check(/\d+/.test(nexCount) && !nexCount.startsWith('176'), `commandes de Nex : filtre « music » (${nexCount})`);
	await go(page, '/fonctionnalites/personnalisation');
	await settle(page);
	await page.type('[data-testid="shortcut-filter"]', 'Ctrl');
	await wait(200);
	check((await page.$$('.prose kbd')).length >= 4, 'raccourcis : le filtre garde des lignes');

	await context.close();
}

async function themes(browser) {
	const context = await browser.createBrowserContext();
	const page = await open(context, VIEWPORTS[0], null);
	await page.emulateMediaFeatures([{ name: 'prefers-color-scheme', value: 'light' }]);
	await go(page, '/');
	check((await page.evaluate(() => document.documentElement.dataset.theme)) === 'light', 'thème : suit le système à la première visite (clair)');
	await page.click('[data-testid="theme-toggle"]');
	await wait(300);
	const toggled = await page.evaluate(() => ({ theme: document.documentElement.dataset.theme, stored: localStorage.getItem('rcord-site-theme'), bg: getComputedStyle(document.body).backgroundColor }));
	check(toggled.theme === 'dark' && toggled.stored === 'dark' && toggled.bg === 'rgb(12, 14, 18)', 'thème : la bascule passe en sombre et le mémorise', JSON.stringify(toggled));
	await page.evaluateOnNewDocument(() => {
		document.addEventListener('readystatechange', () => {
			if (document.readyState === 'interactive') window.__early = document.documentElement.dataset.theme;
		});
	});
	await page.reload({ waitUntil: 'networkidle0' });
	const early = await page.evaluate(() => ({ early: window.__early, now: document.documentElement.dataset.theme }));
	check(early.early === 'dark' && early.now === 'dark', 'thème : rechargement sans flash, sombre posé avant le premier rendu', JSON.stringify(early));
	await context.close();
}

async function reduced(browser) {
	const context = await browser.createBrowserContext();
	const page = await open(context, VIEWPORTS[0], 'dark', { reduced: true });
	await go(page, '/');
	await wait(300);
	const state = await page.evaluate(() => {
		const line = document.querySelector('h1 .line > span');
		const hidden = [...document.querySelectorAll('.reveal')].filter((node) => getComputedStyle(node).opacity !== '1').length;
		const pulse = document.querySelector('[data-testid="architecture"] .link.on .pulse');
		const base = document.querySelector('[data-testid="architecture"] .base');
		return {
			line: line ? parseFloat(getComputedStyle(line).animationDuration) : -1,
			hidden,
			reveals: document.querySelectorAll('.reveal').length,
			pulse: pulse ? getComputedStyle(pulse).animationName : '',
			base: base ? getComputedStyle(base).strokeDashoffset : '',
			smooth: getComputedStyle(document.documentElement).scrollBehavior
		};
	});
	check(state.line < 0.01 && state.hidden === 0 && state.reveals > 8 && state.pulse === 'none' && parseFloat(state.base) === 0 && state.smooth === 'auto', 'mouvement réduit : aucune animation, tout le contenu visible d’emblée', JSON.stringify(state));
	await page.click('[data-testid="demo-games"]');
	await wait(100);
	check((await page.$eval('#demo-panel', (node) => node.getAttribute('data-view'))) === 'games', 'mouvement réduit : les onglets restent utilisables');
	await context.close();
}

async function noScript(browser) {
	const context = await browser.createBrowserContext();
	const page = await open(context, VIEWPORTS[0], 'dark', { scriptless: true });
	await page.setJavaScriptEnabled(false);
	await go(page, '/guides/caddy-https');
	const guide = await page.evaluate(() => ({ title: document.querySelector('h1')?.textContent, code: document.querySelectorAll('figure.code pre').length, tokens: document.querySelectorAll('figure.code [class^="tk-"]').length }));
	check(Boolean(guide.title) && guide.code >= 3 && guide.tokens > 20, 'sans JavaScript : un guide se lit, code coloré compris', JSON.stringify(guide));
	await go(page, '/');
	const home = await page.evaluate(() => {
		const hidden = [...document.querySelectorAll('main section *')].filter((node) => node.children.length === 0 && node.textContent?.trim() && getComputedStyle(node).opacity === '0').length;
		return { hidden, sections: document.querySelectorAll('main section').length };
	});
	check(home.hidden === 0 && home.sections >= 10, 'sans JavaScript : aucun contenu de la vitrine ne reste invisible', JSON.stringify(home));
	await context.close();
}

async function mobile(browser) {
	const context = await browser.createBrowserContext();
	const page = await open(context, VIEWPORTS[2], 'light');
	await go(page, '/');
	await settle(page);
	await page.click('button.burger');
	await wait(350);
	const menu = await page.evaluate(() => ({ open: document.querySelector('button.burger')?.getAttribute('aria-expanded'), links: [...document.querySelectorAll('#menu-mobile a')].filter((node) => node.offsetParent !== null).length }));
	check(menu.open === 'true' && menu.links >= 8, `mobile : le menu s’ouvre avec ${menu.links} liens`, JSON.stringify(menu));
	await shot(page, 'light-390-menu');
	const small = await page.evaluate(() =>
		[...document.querySelectorAll('#menu-mobile a, button.burger, [data-testid="theme-toggle"], [data-testid="search-open"]')]
			.filter((node) => node.offsetParent !== null)
			.map((node) => node.getBoundingClientRect())
			.filter((box) => box.height < 40).length
	);
	check(small === 0, 'mobile : cibles tactiles de la navigation à 40 px au moins', `${small} trop petites`);
	await page.click('button.burger');
	await wait(250);
	await page.evaluate(() => document.querySelector('[data-testid="arch-chip-nex"]')?.scrollIntoView({ block: 'center', behavior: 'instant' }));
	await wait(300);
	await page.click('[data-testid="arch-chip-nex"]');
	await wait(300);
	check((await page.$eval('[data-testid="arch-detail"] h3', (node) => node.firstChild?.textContent?.trim())) === 'Bot Nex', 'mobile : les puces du schéma choisissent un composant sans défilement horizontal');
	await shot(page, 'light-390-schema-puces', '[data-testid="architecture"]');
	await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' }));
	await page.click('button.burger');
	await wait(350);
	await page.click('#menu-mobile a[href$="/download"]');
	await page.waitForFunction((base) => location.pathname === `${base}/download`, {}, BASE);
	await settle(page);
	check((await overflow(page)) <= 0, 'mobile : Télécharger sans débordement après navigation');
	await page.screenshot({ path: join(OUT, 'light-390-download-entier.png'), fullPage: true });
	await go(page, '/');
	await settle(page);
	await page.screenshot({ path: join(OUT, 'light-390-accueil-entier.png'), fullPage: true });
	await go(page, '/guides/oauth-spotify');
	await settle(page);
	await page.screenshot({ path: join(OUT, 'light-390-oauth-entier.png'), fullPage: true });
	await context.close();
}

async function hosting(browser) {
	for (const path of ['/guides/nex-musique', '/guides/oauth-spotify', '/download', '/securite', '/faq']) {
		const response = await fetch(`${HOME}${path}`);
		const body = await response.text();
		check(response.status === 200 && body.includes('<h1'), `accès direct ${path} : 200`, String(response.status));
	}
	const context = await browser.createBrowserContext();
	const page = await open(context, VIEWPORTS[0], 'dark');
	expected404 += 1;
	const response = await page.goto(`${HOME}/guides/cette-page-n-existe-pas`, { waitUntil: 'networkidle0' });
	await wait(300);
	const lost = await page.evaluate(() => ({ title: document.querySelector('h1')?.textContent ?? '', home: Boolean(document.querySelector('main a[href]')) }));
	check(response?.status() === 404 && lost.title.length > 0 && lost.home, `adresse inconnue : 404 avec une page d’erreur utile (« ${lost.title} »)`, JSON.stringify(lost));
	await shot(page, 'dark-1440-404');
	expected404 -= 1;
	await context.close();
}

async function main() {
	if (!CHROME) throw new Error('Chrome introuvable : définissez CHROME_PATH');
	if (!existsSync(join(ROOT, 'index.html'))) throw new Error('dist/ est absent : lancez npm run build');
	mkdirSync(OUT, { recursive: true });
	const server = await serve({ root: ROOT, base: BASE === '' ? '/' : BASE, port: PORT, host: '127.0.0.1' });
	const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ['--headless=new', '--no-first-run', '--disable-extensions', '--force-color-profile=srgb'] });
	try {
		info(`site servi sur ${HOME}/, Chrome ${await browser.version()}`);
		const pages = JSON.parse(readFileSync(join(ROOT, 'search.json'), 'utf8'))
			.filter((entry) => entry.kind === 'page')
			.map((entry) => entry.href.slice(BASE.length) || '/');
		const unique = [...new Set(pages)];
		if (QUICK) {
			await everyPage(browser, unique);
			await hosting(browser);
		} else {
			const steps = { matrix: () => matrix(browser), pages: () => everyPage(browser, unique), interactions: () => interactions(browser), themes: () => themes(browser), reduced: () => reduced(browser), noscript: () => noScript(browser), mobile: () => mobile(browser), hosting: () => hosting(browser) };
			for (const [name, run] of Object.entries(steps)) {
				if (ONLY.length === 0 || ONLY.includes(name)) await run();
			}
		}
		check(problems.length === 0, 'aucune erreur de console, requête externe, réponse en erreur ni exception sur tout le scénario', problems.slice(0, 12).join(' || '));
	} finally {
		await browser.close();
		await new Promise((done) => server.close(done));
	}
	console.log(`\n${report.ok} OK, ${report.failed.length} échec(s), ${problems.length} problème(s) réseau ou console`);
	if (report.failed.length > 0) {
		for (const line of report.failed) console.log(` - ${line}`);
		process.exitCode = 1;
	}
}

await main();
