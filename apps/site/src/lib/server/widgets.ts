import { ENV_GROUPS, ENV_VARS } from '../../content/env';
import nex from '../../content/data/nex-commands.json';
import { FAQ, type FaqEntry } from '../../content/faq';
import { SHORTCUTS, type Shortcut } from '../../content/shortcuts';
import { AREAS, TROUBLES, type Trouble } from '../../content/troubleshooting';
import { escapeHtml, slugify, type Segment } from './markdown';

export type InlineVar = {
	name: string;
	service: string;
	group: string;
	fallback: string;
	rule: string;
	secret: boolean;
	guide: string | null;
};

export type NexCommand = {
	id: string;
	name: string;
	root: string;
	description: string;
	access: string;
	dm: boolean;
	cooldown: number;
	params: Array<{ name: string; description: string; type: string; required: boolean; choices?: string[] }>;
};

export type WidgetData = {
	envReference?: { groups: Array<{ id: string; label: string }>; vars: InlineVar[] };
	nexCommands?: { roots: Array<{ name: string; description: string }>; commands: NexCommand[] };
	shortcuts?: Shortcut[];
	troubleshooting?: { areas: string[]; items: Array<Trouble & { href: string | null }> };
	faqUsers?: Array<FaqEntry & { href: string | null }>;
	faqAdmins?: Array<FaqEntry & { href: string | null }>;
};

export function inline(text: string): string {
	return escapeHtml(text).replace(/`([^`]+)`/g, '<code>$1</code>');
}

function envReference(base: string): NonNullable<WidgetData['envReference']> {
	return {
		groups: Object.entries(ENV_GROUPS).map(([id, label]) => ({ id, label })),
		vars: ENV_VARS.map((entry) => ({
			name: entry.name,
			service: entry.service,
			group: entry.group,
			fallback: inline(entry.fallback),
			rule: inline(entry.rule),
			secret: entry.secret === true,
			guide: entry.guide ? `${base}${entry.guide}` : null
		}))
	};
}

function nexCommands(): NonNullable<WidgetData['nexCommands']> {
	return {
		roots: nex.roots,
		commands: nex.commands.map((command) => ({
			id: `cmd-${slugify(command.name)}`,
			name: command.name,
			root: command.root,
			description: command.description,
			access: command.access,
			dm: command.dm === true,
			cooldown: Number(command.cooldown ?? 0),
			params: command.params.map((param) => {
				const choices = (param as { choices?: unknown }).choices;
				return {
					name: param.name,
					description: param.description,
					type: param.type,
					required: param.required === true,
					...(Array.isArray(choices) ? { choices: choices.map((choice) => String(choice)) } : {})
				};
			})
		}))
	};
}

export const WIDGETS = ['env-generator', 'env-reference', 'nex-commands', 'shortcuts', 'troubleshooting', 'faq-utilisateurs', 'faq-administrateurs'];

export function widgetData(segments: Segment[], base: string): WidgetData {
	const names = new Set(segments.flatMap((segment) => (segment.kind === 'widget' ? [segment.name] : [])));
	for (const name of names) {
		if (!WIDGETS.includes(name)) throw new Error(`unknown widget "${name}"`);
	}
	const data: WidgetData = {};
	if (names.has('env-reference') || names.has('env-generator')) data.envReference = envReference(base);
	if (names.has('nex-commands')) data.nexCommands = nexCommands();
	if (names.has('shortcuts')) data.shortcuts = SHORTCUTS;
	if (names.has('troubleshooting')) {
		data.troubleshooting = { areas: AREAS, items: TROUBLES.map((entry) => ({ ...entry, href: entry.link ? `${base}${entry.link.href}` : null })) };
	}
	const faq = (audience: FaqEntry['audience']) => FAQ.filter((entry) => entry.audience === audience).map((entry) => ({ ...entry, href: entry.link ? `${base}${entry.link.href}` : null }));
	if (names.has('faq-utilisateurs')) data.faqUsers = faq('utilisateurs');
	if (names.has('faq-administrateurs')) data.faqAdmins = faq('administrateurs');
	return data;
}
