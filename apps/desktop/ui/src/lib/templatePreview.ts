export const TEMPLATE_FORMAT = "rcord_template_v1";
export const TEMPLATE_MAX_BYTES = 512 * 1024;
export const TEMPLATE_CHANNELS_MAX = 500;
export const TEMPLATE_ROLES_MAX = 249;
export const TEMPLATE_RULES_MAX = 25;

export type TemplateChannelKind = "text" | "voice" | "category" | "forum" | "stage" | "media";

export type TemplatePreviewChannel = {
  id: string;
  name: string;
  kind: TemplateChannelKind;
  parentId: string | null;
  position: number;
};

export type TemplateCategory = { name: string | null; channels: TemplatePreviewChannel[] };

export type TemplatePreview = {
  name: string;
  description: string;
  categories: TemplateCategory[];
  roles: { name: string; color: number }[];
  counts: { channels: number; roles: number; automod: number; automations: number };
  template: Record<string, unknown>;
};

export type TemplateReading = { preview: TemplatePreview } | { error: string };

const KINDS: readonly TemplateChannelKind[] = ["text", "voice", "category", "forum", "stage", "media"];

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function list(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

function name(value: unknown): string | null {
  if (typeof value !== "string") {
    return null;
  }
  const trimmed = value.trim();
  return trimmed.length >= 1 && [...trimmed].length <= 64 ? trimmed : null;
}

function identifier(value: unknown): string | null {
  return typeof value === "string" && /^\d{1,20}$/.test(value) ? value : null;
}

export function byteLength(text: string): number {
  return new TextEncoder().encode(text).length;
}

function readChannels(entries: unknown[]): TemplatePreviewChannel[] | string {
  const channels: TemplatePreviewChannel[] = [];
  const seen = new Set<string>();
  for (const entry of entries) {
    const channel = record(entry);
    const id = identifier(channel?.id);
    const label = name(channel?.name);
    const kind = channel?.kind;
    if (channel === null || id === null || label === null) {
      return "Un salon du modèle n'a pas d'identifiant ou de nom valide.";
    }
    if (typeof kind !== "string" || !KINDS.includes(kind as TemplateChannelKind)) {
      return `Le salon « ${label} » a un type inconnu.`;
    }
    if (seen.has(id)) {
      return "Deux salons du modèle partagent le même identifiant.";
    }
    seen.add(id);
    channels.push({
      id,
      name: label,
      kind: kind as TemplateChannelKind,
      parentId: identifier(channel.parent_id),
      position: typeof channel.position === "number" ? channel.position : 0,
    });
  }
  return channels;
}

function grouped(channels: TemplatePreviewChannel[]): TemplateCategory[] | string {
  const byPosition = (left: TemplatePreviewChannel, right: TemplatePreviewChannel): number =>
    left.position - right.position || left.name.localeCompare(right.name);
  const categories = channels.filter((channel) => channel.kind === "category").sort(byPosition);
  const known = new Set(categories.map((category) => category.id));
  for (const channel of channels) {
    if (channel.parentId !== null && (channel.kind === "category" || !known.has(channel.parentId))) {
      return `Le salon « ${channel.name} » est rangé dans une catégorie absente du modèle.`;
    }
  }
  const loose = channels
    .filter((channel) => channel.kind !== "category" && channel.parentId === null)
    .sort(byPosition);
  const groups: TemplateCategory[] = loose.length > 0 ? [{ name: null, channels: loose }] : [];
  for (const category of categories) {
    groups.push({
      name: category.name,
      channels: channels.filter((channel) => channel.parentId === category.id).sort(byPosition),
    });
  }
  return groups;
}

export function readTemplate(text: string): TemplateReading {
  if (byteLength(text) > TEMPLATE_MAX_BYTES) {
    return { error: "Le modèle dépasse 512 Ko." };
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return { error: "Le fichier n'est pas un JSON valide." };
  }
  const template = record(parsed);
  if (template === null || template.format !== TEMPLATE_FORMAT) {
    return { error: "Ce fichier n'est pas un modèle rcord (rcord_template_v1)." };
  }
  const guild = record(template.guild);
  const guildName = name(guild?.name);
  if (guild === null || guildName === null) {
    return { error: "Le modèle n'indique pas de nom de serveur valide." };
  }
  const channelEntries = list(template.channels);
  const roleEntries = list(template.roles);
  const automod = list(template.automod_rules);
  const automations = list(template.automations);
  if (channelEntries.length > TEMPLATE_CHANNELS_MAX) {
    return { error: `Un modèle contient au plus ${TEMPLATE_CHANNELS_MAX} salons.` };
  }
  if (roleEntries.length > TEMPLATE_ROLES_MAX) {
    return { error: `Un modèle contient au plus ${TEMPLATE_ROLES_MAX} rôles.` };
  }
  if (automod.length > TEMPLATE_RULES_MAX || automations.length > TEMPLATE_RULES_MAX) {
    return { error: `Un modèle contient au plus ${TEMPLATE_RULES_MAX} règles de chaque sorte.` };
  }
  const channels = readChannels(channelEntries);
  if (typeof channels === "string") {
    return { error: channels };
  }
  const categories = grouped(channels);
  if (typeof categories === "string") {
    return { error: categories };
  }
  const roles: { name: string; color: number }[] = [];
  for (const entry of roleEntries) {
    const role = record(entry);
    const label = name(role?.name);
    if (role === null || label === null || identifier(role.id) === null) {
      return { error: "Un rôle du modèle n'a pas d'identifiant ou de nom valide." };
    }
    const color = typeof role.color === "number" && role.color >= 0 && role.color <= 0xffffff ? role.color : 0;
    roles.push({ name: label, color });
  }
  const description = typeof guild.description === "string" ? guild.description.trim().slice(0, 300) : "";
  return {
    preview: {
      name: guildName,
      description,
      categories,
      roles,
      counts: {
        channels: channels.filter((channel) => channel.kind !== "category").length,
        roles: roles.length,
        automod: automod.length,
        automations: automations.length,
      },
      template,
    },
  };
}

export function templateFileName(guildName: string, now: Date = new Date()): string {
  const slug = guildName
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40);
  const day = now.toISOString().slice(0, 10);
  return `${slug === "" ? "serveur" : slug}-${day}.rcord-template.json`;
}

export function channelGlyph(kind: TemplateChannelKind): "volume" | "forum" | "radio" | "hash" | "image" {
  switch (kind) {
    case "voice":
      return "volume";
    case "forum":
      return "forum";
    case "media":
      return "image";
    case "stage":
      return "radio";
    default:
      return "hash";
  }
}
