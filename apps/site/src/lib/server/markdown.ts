import MarkdownIt from 'markdown-it';
import { createCssVariablesTheme, createHighlighter, type Highlighter, type LanguageRegistration } from 'shiki';
import { ENV_VARS, type EnvVar } from '../../content/env';
import { nexVariables, type NexVar } from '../../content/nex-env';
import { siteConfig } from '../siteConfig';

type Md = InstanceType<typeof MarkdownIt>;
type Token = ReturnType<Md['parse']>[number];

export type Heading = { id: string; text: string; level: 2 | 3 };
export type Segment = { kind: 'html'; html: string } | { kind: 'widget'; name: string };
export type Rendered = { segments: Segment[]; headings: Heading[]; text: string };

const ORIGIN_TOKEN = 'DYNORIGINX';
const HOST_TOKEN = 'DYNHOSTX';
const DEFAULT_ORIGIN = siteConfig.defaultDomain;
const DEFAULT_HOST = new URL(siteConfig.defaultDomain).hostname;

const caddyfile: LanguageRegistration = {
	name: 'caddyfile',
	scopeName: 'source.caddyfile',
	repository: {},
	patterns: [
		{ name: 'string.quoted.double.caddyfile', begin: '"', end: '"' },
		{ name: 'constant.other.placeholder.caddyfile', match: '\\{[$a-zA-Z_][^}\\s]*\\}' },
		{ name: 'entity.name.function.caddyfile', match: '^(https?://\\S+|\\(\\w+\\))(?=\\s*\\{)' },
		{ name: 'variable.parameter.caddyfile', match: '@[a-zA-Z_][\\w-]*' },
		{ name: 'keyword.control.caddyfile', match: '^\\s*[a-z_]+(?=\\s|$)' },
		{ name: 'constant.numeric.caddyfile', match: '\\b\\d+(\\.\\d+){0,3}(:\\d+)?\\b' }
	]
};

const LANGUAGES: Record<string, string> = {
	bash: 'bash',
	sh: 'bash',
	powershell: 'powershell',
	env: 'dotenv',
	ini: 'ini',
	yaml: 'yaml',
	json: 'json',
	ts: 'typescript',
	python: 'python',
	css: 'css',
	caddyfile: 'caddyfile',
	text: 'text'
};

const LABELS: Record<string, string> = {
	bash: 'bash',
	powershell: 'PowerShell',
	dotenv: '.env',
	ini: 'ini',
	yaml: 'yaml',
	json: 'json',
	typescript: 'TypeScript',
	python: 'Python',
	css: 'CSS',
	caddyfile: 'Caddyfile',
	text: 'texte'
};

const theme = createCssVariablesTheme({ name: 'rcord', variablePrefix: '--shiki-', fontStyle: false });

let highlighterPromise: Promise<Highlighter> | undefined;

function highlighter(): Promise<Highlighter> {
	highlighterPromise ??= createHighlighter({
		themes: [theme],
		langs: ['bash', 'powershell', 'dotenv', 'ini', 'yaml', 'json', 'typescript', 'python', 'css', caddyfile]
	});
	return highlighterPromise;
}

const COPY_ICON =
	'<svg class="icon-copy" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></svg><svg class="icon-check" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5"/></svg>';

export function escapeHtml(value: string): string {
	return value.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

export function slugify(value: string): string {
	return value
		.normalize('NFD')
		.replace(/[̀-ͯ]/g, '')
		.toLowerCase()
		.replace(/[’']/g, '-')
		.replace(/[^a-z0-9]+/g, '-')
		.replace(/^-+|-+$/g, '');
}

function classify(html: string): string {
	const classed = html.replace(/ style="([^"]*)"/g, (_match, style: string) => {
		const token = /color:var\(--shiki-token-([a-z-]+)\)/.exec(style);
		return token ? ` class="tk-${token[1]}"` : '';
	});
	if (classed.includes(' style=')) {
		throw new Error('highlighted code still carries an inline style');
	}
	return classed;
}

function withDynamics(html: string): string {
	return html
		.split(ORIGIN_TOKEN)
		.join(`<span class="dyn" data-dyn="origin">${escapeHtml(DEFAULT_ORIGIN)}</span>`)
		.split(HOST_TOKEN)
		.join(`<span class="dyn" data-dyn="host">${escapeHtml(DEFAULT_HOST)}</span>`);
}

function plain(markdown: string): string {
	return markdown
		.split(ORIGIN_TOKEN)
		.join(DEFAULT_ORIGIN)
		.split(HOST_TOKEN)
		.join(DEFAULT_HOST)
		.replace(/```[a-z]*\n/g, '')
		.replace(/```/g, '')
		.replace(/^::\w+.*$/gm, '')
		.replace(/^\|?\s*-{3,}.*$/gm, '')
		.replace(/[`*_>#|\[\]]/g, ' ')
		.replace(/\s+/g, ' ')
		.trim();
}

function variableTable(md: Md, rows: Array<EnvVar | NexVar>, missing: string[], seen: Set<string>): string {
	if (missing.length > 0) {
		throw new Error(`unknown variables in a directive: ${missing.join(', ')}`);
	}
	const body = rows
		.map((row) => {
			const badge = row.secret ? ' <span class="badge-secret">secret</span>' : '';
			const id = seen.has(row.name) ? '' : ` id="var-${row.name}"`;
			seen.add(row.name);
			return `<tr${id}><td><code>${row.name}</code>${badge}</td><td>${md.renderInline(row.fallback)}</td><td>${md.renderInline(row.rule)}</td></tr>`;
		})
		.join('');
	return `<div class="table-wrap" tabindex="0" role="region" aria-label="Variables d’environnement"><table class="vars"><thead><tr><th scope="col">Variable</th><th scope="col">Défaut</th><th scope="col">Règle</th></tr></thead><tbody>${body}</tbody></table></div>`;
}

function build(base: string, headings: Heading[], highlight: Highlighter): Md {
	const md = new MarkdownIt({ html: false, linkify: false, typographer: false });
	const used = new Set<string>();

	md.core.ruler.push('callouts', (state) => {
		const tokens = state.tokens;
		for (let index = 0; index < tokens.length; index += 1) {
			const open = tokens[index];
			if (!open || open.type !== 'blockquote_open') continue;
			const inline = tokens[index + 2];
			if (!inline || inline.type !== 'inline') continue;
			const match = /^\[!(NOTE|WARNING|OK)\]\s*(.*)$/.exec(inline.content.split('\n')[0] ?? '');
			if (!match) continue;
			const kind = (match[1] ?? 'NOTE').toLowerCase();
			open.meta = { callout: kind, title: match[2] ?? '' };
			const children = inline.children ?? [];
			const cut = children.findIndex((child) => child.type === 'softbreak');
			inline.children = cut === -1 ? [] : children.slice(cut + 1);
			let depth = 0;
			for (let cursor = index; cursor < tokens.length; cursor += 1) {
				const current = tokens[cursor];
				if (!current) continue;
				if (current.type === 'blockquote_open') depth += 1;
				if (current.type === 'blockquote_close') {
					depth -= 1;
					if (depth === 0) {
						current.meta = { callout: kind };
						break;
					}
				}
			}
		}
	});

	md.renderer.rules.blockquote_open = (tokens, index) => {
		const meta = tokens[index]?.meta as { callout?: string; title?: string } | null;
		if (!meta?.callout) return '<blockquote>';
		const title = meta.title ? `<p class="callout-title">${md.renderInline(meta.title)}</p>` : '';
		return `<aside class="callout callout-${meta.callout}">${title}`;
	};
	md.renderer.rules.blockquote_close = (tokens, index) => {
		const meta = tokens[index]?.meta as { callout?: string } | null;
		return meta?.callout ? '</aside>' : '</blockquote>';
	};

	md.renderer.rules.heading_open = (tokens, index) => {
		const token = tokens[index] as Token;
		const inline = tokens[index + 1] as Token;
		const level = Number(token.tag.slice(1));
		const explicit = /\s*\{#([a-z0-9-]+)\}\s*$/.exec(inline.content);
		if (explicit) {
			inline.content = inline.content.replace(/\s*\{#[a-z0-9-]+\}\s*$/, '');
			const last = inline.children?.[inline.children.length - 1];
			if (last && last.type === 'text') {
				last.content = last.content.replace(/\s*\{#[a-z0-9-]+\}\s*$/, '');
			}
		}
		const text = (inline.children ?? [])
			.map((child) => child.content)
			.join('')
			.split(ORIGIN_TOKEN)
			.join(DEFAULT_ORIGIN)
			.split(HOST_TOKEN)
			.join(DEFAULT_HOST);
		let id = explicit?.[1] ?? slugify(text);
		if (used.has(id)) {
			let suffix = 2;
			while (used.has(`${id}-${suffix}`)) suffix += 1;
			id = `${id}-${suffix}`;
		}
		used.add(id);
		if (level === 2 || level === 3) {
			headings.push({ id, text, level });
		}
		return `<${token.tag} id="${id}"><a class="anchor" href="#${id}" aria-label="Copier le lien vers « ${escapeHtml(text)} »">#</a>`;
	};

	md.renderer.rules.table_open = () => '<div class="table-wrap" tabindex="0" role="region" aria-label="Tableau"><table>';
	md.renderer.rules.table_close = () => '</table></div>';
	md.renderer.rules.th_open = () => '<th scope="col">';

	const defaultLink = md.renderer.rules.link_open ?? ((tokens, index, options, _env, self) => self.renderToken(tokens, index, options));
	md.renderer.rules.link_open = (tokens, index, options, env, self) => {
		const token = tokens[index] as Token;
		const href = String(token.attrGet('href') ?? '');
		if (href.startsWith('/')) {
			token.attrSet('href', `${base}${href}`);
		} else if (/^https?:/.test(href)) {
			token.attrSet('rel', 'noopener noreferrer');
			token.attrSet('target', '_blank');
		}
		return defaultLink(tokens, index, options, env, self);
	};

	md.renderer.rules.fence = (tokens, index) => {
		const token = tokens[index] as Token;
		const asked = token.info.trim().split(/\s+/)[0] ?? '';
		const lang = LANGUAGES[asked];
		if (!lang) {
			throw new Error(`code block language "${asked}" is not registered`);
		}
		const code = token.content.replace(/\n$/, '');
		const html = classify(highlight.codeToHtml(code, { lang, theme: 'rcord' }));
		const label = LABELS[lang] ?? lang;
		return `<figure class="code" data-lang="${lang}"><figcaption><span class="code-lang">${label}</span><button class="copy" type="button" aria-label="Copier le code"><span class="copy-label" aria-hidden="true">Copier</span>${COPY_ICON}</button></figcaption>${html}</figure>`;
	};

	return md;
}

export async function renderMarkdown(source: string, base: string): Promise<Rendered> {
	const highlight = await highlighter();
	const headings: Heading[] = [];
	const md = build(base, headings, highlight);
	const prepared = source.split('{{origin}}').join(ORIGIN_TOKEN).split('{{host}}').join(HOST_TOKEN);
	const segments: Segment[] = [];
	const seen = new Set<string>();
	let buffer: string[] = [];
	let fenced = false;

	const flush = () => {
		const chunk = buffer.join('\n').trim();
		buffer = [];
		if (chunk) {
			segments.push({ kind: 'html', html: withDynamics(md.render(chunk)) });
		}
	};

	for (const line of prepared.split(/\r?\n/)) {
		if (line.startsWith('```')) fenced = !fenced;
		const directive = fenced ? null : /^::(env|nexenv|widget)\s+(.+)$/.exec(line);
		if (!directive) {
			buffer.push(line);
			continue;
		}
		flush();
		const names = (directive[2] ?? '').trim().split(/\s+/);
		if (directive[1] === 'widget') {
			segments.push({ kind: 'widget', name: names[0] ?? '' });
		} else if (directive[1] === 'env') {
			const rows = names.map((name) => ENV_VARS.find((entry) => entry.name === name));
			const missing = names.filter((_name, index) => !rows[index]);
			segments.push({ kind: 'html', html: withDynamics(variableTable(md, rows.filter((row): row is EnvVar => Boolean(row)), missing, seen)) });
		} else {
			const all = names[0] === '*';
			const rows = all ? nexVariables : names.map((name) => nexVariables.find((entry) => entry.name === name));
			const missing = all ? [] : names.filter((_name, index) => !rows[index]);
			segments.push({ kind: 'html', html: variableTable(md, rows.filter((row): row is NexVar => Boolean(row)), missing, seen) });
		}
	}
	flush();

	const leftovers = segments.some((segment) => segment.kind === 'html' && /\{\{[a-z]+\}\}/.test(segment.html));
	if (leftovers) {
		throw new Error('an unknown {{placeholder}} is left in a document');
	}
	return { segments, headings, text: plain(prepared) };
}

export async function codeBlock(lang: string, code: string): Promise<string> {
	const rendered = await renderMarkdown(`\`\`\`${lang}\n${code.trim()}\n\`\`\``, '');
	const first = rendered.segments[0];
	if (!first || first.kind !== 'html') throw new Error('a code block did not render');
	return first.html;
}
