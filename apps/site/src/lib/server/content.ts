import { ENV_VARS } from '../../content/env';
import { nexVariables } from '../../content/nex-env';
import nex from '../../content/data/nex-commands.json';
import { FAQ } from '../../content/faq';
import { FEATURE_SLUGS, GUIDE_SLUGS } from '../slugs';
import { TROUBLES } from '../../content/troubleshooting';
import { renderMarkdown, slugify, type Heading, type Rendered } from './markdown';

export type Collection = 'guides' | 'fonctionnalites' | 'pages';

export type DocMeta = {
	collection: Collection;
	slug: string;
	path: string;
	title: string;
	nav: string;
	group: string;
	order: number;
	summary: string;
};

export type Doc = DocMeta & Rendered & { previous: DocMeta | null; next: DocMeta | null };

export type NavGroup = { id: string; label: string; items: DocMeta[] };

export type SearchEntry = {
	kind: 'page' | 'section' | 'variable' | 'commande' | 'fournisseur' | 'code';
	title: string;
	detail: string;
	href: string;
	keywords: string;
};

export const GROUPS: Record<Collection, Array<{ id: string; label: string }>> = {
	guides: [
		{ id: 'installer', label: 'Installer rcord' },
		{ id: 'reseau', label: 'Réseau et vocal' },
		{ id: 'compte', label: 'Compte et identité' },
		{ id: 'oauth', label: 'Connexions de comptes' },
		{ id: 'nex', label: 'Bot Nex' },
		{ id: 'exploitation', label: 'Exploitation' }
	],
	fonctionnalites: [{ id: 'usage', label: 'Guide utilisateur' }],
	pages: [{ id: 'pages', label: 'Aide et sécurité' }]
};

const sources = import.meta.glob<string>('../../content/{guides,fonctionnalites,pages}/*.md', {
	query: '?raw',
	import: 'default',
	eager: true
});

type Parsed = { meta: DocMeta; body: string };

function parse(file: string, raw: string): Parsed {
	const match = /^---\r?\n([\s\S]*?)\r?\n---\r?\n([\s\S]*)$/.exec(raw);
	if (!match) {
		throw new Error(`${file} has no front matter`);
	}
	const fields = new Map<string, string>();
	for (const line of (match[1] ?? '').split(/\r?\n/)) {
		const separator = line.indexOf(':');
		if (separator > 0) {
			fields.set(line.slice(0, separator).trim(), line.slice(separator + 1).trim());
		}
	}
	const parts = file.split('/');
	const collection = parts[parts.length - 2] as Collection;
	const slug = (parts[parts.length - 1] ?? '').replace(/\.md$/, '');
	const required = (name: string): string => {
		const value = fields.get(name);
		if (!value) throw new Error(`${file} lacks the "${name}" field`);
		return value;
	};
	const title = required('title');
	return {
		meta: {
			collection,
			slug,
			path: collection === 'pages' ? `/${slug}` : `/${collection}/${slug}`,
			title,
			nav: fields.get('nav') ?? title,
			group: required('group'),
			order: Number(required('order')),
			summary: required('summary')
		},
		body: match[2] ?? ''
	};
}

const parsed: Parsed[] = Object.entries(sources).map(([file, raw]) => parse(file, raw));

function ordered(collection: Collection): Parsed[] {
	const groups = GROUPS[collection].map((group) => group.id);
	return parsed
		.filter((entry) => entry.meta.collection === collection)
		.sort((left, right) => {
			const byGroup = groups.indexOf(left.meta.group) - groups.indexOf(right.meta.group);
			return byGroup !== 0 ? byGroup : left.meta.order - right.meta.order;
		});
}

const DECLARED: Partial<Record<Collection, string[]>> = { guides: GUIDE_SLUGS, fonctionnalites: FEATURE_SLUGS };

export function listDocs(collection: Collection): DocMeta[] {
	const docs = ordered(collection).map((entry) => entry.meta);
	const declared = DECLARED[collection];
	if (declared) {
		const found = docs.map((doc) => doc.slug).sort();
		if (found.join(',') !== [...declared].sort().join(',')) {
			throw new Error(`src/lib/slugs.ts does not list the ${collection} of src/content: ${found.join(', ')}`);
		}
	}
	return docs;
}

export function navigation(collection: Collection): NavGroup[] {
	const docs = listDocs(collection);
	return GROUPS[collection]
		.map((group) => ({ ...group, items: docs.filter((doc) => doc.group === group.id) }))
		.filter((group) => group.items.length > 0);
}

export async function getDoc(collection: Collection, slug: string, base: string): Promise<Doc | null> {
	const docs = ordered(collection);
	const index = docs.findIndex((entry) => entry.meta.slug === slug);
	const found = docs[index];
	if (!found) return null;
	const rendered = await renderMarkdown(found.body, base);
	return {
		...found.meta,
		...rendered,
		previous: docs[index - 1]?.meta ?? null,
		next: docs[index + 1]?.meta ?? null
	};
}

const PROVIDERS: Array<{ title: string; href: string; keywords: string }> = [
	{ title: 'GitHub', href: '/guides/oauth-github', keywords: 'oauth github pkce callback connexion' },
	{ title: 'Spotify', href: '/guides/oauth-spotify', keywords: 'oauth spotify pkce statut écoute musique callback connexion' },
	{ title: 'Twitch', href: '/guides/oauth-twitch', keywords: 'oauth twitch secret callback connexion' },
	{ title: 'Steam', href: '/guides/oauth-steam', keywords: 'openid steam clé web api connexion' },
	{ title: 'Riot Games', href: '/guides/oauth-riot', keywords: 'oauth riot rso league valorant riot id connexion' },
	{ title: 'Domaine', href: '/guides/connexion-domaine', keywords: 'domaine dns txt well-known vérification connexion' }
];

const STATIC_PAGES: Array<{ title: string; detail: string; href: string; keywords: string }> = [
	{ title: 'Accueil', detail: 'Vitrine, architecture et maturité du projet', href: '/', keywords: 'vitrine accueil architecture comparatif maturité' },
	{ title: 'Télécharger et installer', detail: 'rcord.exe, client web, déploiement du serveur, calculateur de ressources', href: '/download', keywords: 'télécharger download installer rcord.exe windows sha256 smartscreen calculateur pi vps docker' },
	{ title: 'Fonctionnalités', detail: 'Guide utilisateur complet', href: '/fonctionnalites', keywords: 'fonctionnalités guide utilisateur encyclopédie' },
	{ title: 'Guides serveur', detail: 'Tous les guides d’installation et de configuration', href: '/guides', keywords: 'guides serveur admin installation configuration setup' }
];

export async function searchIndex(base: string): Promise<SearchEntry[]> {
	const entries: SearchEntry[] = [];
	const codes = new Map<string, { href: string; title: string }>();
	for (const page of STATIC_PAGES) {
		entries.push({ kind: 'page', title: page.title, detail: page.detail, href: `${base}${page.href}`, keywords: page.keywords });
	}
	for (const entry of parsed) {
		const rendered = await renderMarkdown(entry.body, base);
		const href = `${base}${entry.meta.path}`;
		entries.push({ kind: 'page', title: entry.meta.title, detail: entry.meta.summary, href, keywords: rendered.text.slice(0, 6000) });
		for (const heading of rendered.headings as Heading[]) {
			if (heading.level !== 2 && heading.level !== 3) continue;
			if (/^(prérequis|étapes|variables \.env exactes|vérification|erreurs fréquentes)$/i.test(heading.text)) continue;
			entries.push({ kind: 'section', title: heading.text, detail: entry.meta.title, href: `${href}#${heading.id}`, keywords: '' });
		}
		for (const code of rendered.text.match(/\b4\d{4}\b/g) ?? []) {
			if (!codes.has(code)) codes.set(code, { href, title: entry.meta.title });
		}
	}
	for (const variable of ENV_VARS) {
		entries.push({
			kind: 'variable',
			title: variable.name,
			detail: variable.rule.replace(/`/g, ''),
			href: `${base}/guides/variables#var-${variable.name}`,
			keywords: `${variable.service} ${variable.group}`
		});
	}
	for (const variable of nexVariables) {
		entries.push({
			kind: 'variable',
			title: variable.name,
			detail: variable.rule.replace(/`/g, ''),
			href: `${base}/guides/variables#var-${variable.name}`,
			keywords: 'nex bot'
		});
	}
	for (const command of nex.commands) {
		entries.push({
			kind: 'commande',
			title: command.name,
			detail: command.description,
			href: `${base}/guides/nex-commandes#cmd-${slugify(command.name)}`,
			keywords: `nex ${command.root} ${command.access}`
		});
	}
	for (const provider of PROVIDERS) {
		entries.push({ kind: 'fournisseur', title: provider.title, detail: 'Connexion de compte vérifiée', href: `${base}${provider.href}`, keywords: provider.keywords });
	}
	for (const entry of TROUBLES) {
		entries.push({ kind: 'section', title: entry.symptom, detail: `Dépannage, ${entry.area}`, href: `${base}/depannage#panne-${entry.id}`, keywords: `${entry.cause} ${entry.fix}` });
	}
	for (const entry of FAQ) {
		entries.push({ kind: 'section', title: entry.question, detail: `FAQ, ${entry.audience}`, href: `${base}/faq#faq-${entry.id}`, keywords: entry.answer });
	}
	for (const [code, where] of codes) {
		entries.push({ kind: 'code', title: `Code ${code}`, detail: where.title, href: where.href, keywords: 'erreur code' });
	}
	return entries;
}
