import { siteConfig } from './siteConfig';

export type Theme = 'dark' | 'light';

export type Domain = {
	origin: string;
	host: string;
	local: boolean;
	ip: boolean;
};

export type DomainResult = { ok: true; domain: Domain } | { ok: false; message: string };

const LOOPBACK = new Set(['localhost', '127.0.0.1', '[::1]']);
const THEME_KEY = 'rcord-site-theme';
const DOMAIN_KEY = 'rcord-site-domain';

export function parseDomain(input: string): DomainResult {
	const raw = input.trim();
	if (raw === '') {
		return { ok: false, message: 'Saisissez une adresse, par exemple https://chat.exemple.fr.' };
	}
	const bare = raw.replace(/^[a-z]+:\/\//i, '');
	const loopback = /^(localhost|127\.0\.0\.1|\[::1\])(:\d+)?(\/|$)/i.test(bare);
	const candidate = /^[a-z]+:\/\//i.test(raw) ? raw : `${loopback ? 'http' : 'https'}://${raw}`;
	let url: URL;
	try {
		url = new URL(candidate);
	} catch {
		return { ok: false, message: 'Cette adresse n’est pas une URL valide.' };
	}
	const local = LOOPBACK.has(url.hostname);
	if (url.protocol !== 'https:' && !(url.protocol === 'http:' && local)) {
		return { ok: false, message: 'rcord n’accepte http:// que pour localhost, 127.0.0.1 et [::1]. Utilisez https://.' };
	}
	if (url.username !== '' || url.password !== '') {
		return { ok: false, message: 'L’adresse ne doit contenir ni identifiant ni mot de passe.' };
	}
	const ip = /^\d{1,3}(\.\d{1,3}){3}$/.test(url.hostname) || url.hostname.startsWith('[');
	if (!local && !ip && !/^[^.]+(\.[^.]+)+$/.test(url.hostname)) {
		return { ok: false, message: 'Saisissez un nom de domaine complet, par exemple chat.exemple.fr.' };
	}
	return { ok: true, domain: { origin: url.origin, host: url.hostname, local, ip } };
}

const fallback = parseDomain(siteConfig.defaultDomain);
const fallbackDomain: Domain = fallback.ok ? fallback.domain : { origin: siteConfig.defaultDomain, host: 'chat.exemple.fr', local: false, ip: false };

class Site {
	theme = $state<Theme>('dark');
	domainInput = $state<string>(siteConfig.defaultDomain);
	domain = $state<Domain>(fallbackDomain);
	domainError = $state<string>('');
	paletteOpen = $state(false);
	started = false;

	start(): void {
		if (this.started) return;
		this.started = true;
		const current = document.documentElement.getAttribute('data-theme');
		this.theme = current === 'light' ? 'light' : 'dark';
		try {
			const stored = localStorage.getItem(DOMAIN_KEY);
			if (stored) this.setDomain(stored);
		} catch {
			this.domainError = '';
		}
	}

	setTheme(next: Theme): void {
		this.theme = next;
		document.documentElement.setAttribute('data-theme', next);
		try {
			localStorage.setItem(THEME_KEY, next);
		} catch {
			return;
		}
	}

	toggleTheme(): void {
		this.setTheme(this.theme === 'dark' ? 'light' : 'dark');
	}

	setDomain(input: string): void {
		this.domainInput = input;
		const result = parseDomain(input);
		if (!result.ok) {
			this.domainError = result.message;
			return;
		}
		this.domainError = '';
		this.domain = result.domain;
		try {
			localStorage.setItem(DOMAIN_KEY, result.domain.origin);
		} catch {
			return;
		}
	}

	resetDomain(): void {
		this.setDomain(siteConfig.defaultDomain);
	}
}

export const site = new Site();
