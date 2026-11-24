import type { Id } from "./api";

export type TriggerKind = "member_join" | "slash_command" | "keyword_match" | "reaction_add";

export type AutomationTrigger =
  | { type: "member_join" }
  | { type: "slash_command"; name: string; description: string }
  | { type: "keyword_match"; channel_id?: Id; keywords: string[] }
  | { type: "reaction_add"; channel_id: Id; message_id: Id; emoji: string; remove_on_unreact?: boolean };

export type AutomationAction =
  | { type: "assign_role"; role_id: Id }
  | { type: "remove_role"; role_id: Id }
  | { type: "send_message"; channel_id?: Id; content: string }
  | { type: "send_embed"; channel_id?: Id; title: string; description?: string; color?: number }
  | { type: "reply_ephemeral"; content: string }
  | { type: "send_welcome_dm"; content: string };

export type ActionKind = AutomationAction["type"];

export type Automation = {
  id: Id;
  guild_id: Id;
  name: string;
  enabled: boolean;
  trigger: AutomationTrigger;
  actions: AutomationAction[];
  cooldown_secs: number;
  created_by?: Id | null;
  created_at: number;
};

export type AutomationBody = {
  name: string;
  enabled: boolean;
  trigger: AutomationTrigger;
  actions: AutomationAction[];
  cooldown_secs: number;
};

export type ActionDraft = {
  type: ActionKind;
  roleId: Id;
  channelId: Id;
  content: string;
  title: string;
  description: string;
  color: string;
};

export type AutomationDraft = {
  name: string;
  enabled: boolean;
  cooldown: number;
  trigger: TriggerKind;
  commandName: string;
  commandDescription: string;
  keywords: string;
  keywordChannel: Id;
  reactionChannel: Id;
  reactionMessage: string;
  emoji: string;
  removeOnUnreact: boolean;
  actions: ActionDraft[];
};

export type Sample = { userId: Id; username: string; server: string; memberCount: number };

export type TemplateId = "welcome" | "rules" | "reaction_roles";

export const AUTOMATIONS_MAX = 25;
export const ACTIONS_MAX = 5;
export const TEXT_MAX = 2_000;
export const KEYWORD_COOLDOWN_MIN = 5;
export const COOLDOWN_MAX = 86_400;
export const AUTOMATION_UPDATE_EVENT = "GUILD_AUTOMATIONS_UPDATE";
export const REACTION_EMOJI = "✅";
export const RULES_TEXT =
  "Bienvenue sur {server}, {username} !\n1. Restez courtois et bienveillant.\n2. Pas de spam ni de publicité.\n3. Utilisez les bons salons.\n4. Respectez les décisions de la modération.";

export const TRIGGER_LABELS: Readonly<Record<TriggerKind, string>> = {
  member_join: "Arrivée d'un membre",
  slash_command: "Commande slash",
  keyword_match: "Mot-clé",
  reaction_add: "Réaction",
};

export const ACTION_LABELS: Readonly<Record<ActionKind, string>> = {
  assign_role: "Attribuer un rôle",
  remove_role: "Retirer un rôle",
  send_message: "Envoyer un message",
  send_embed: "Envoyer un embed",
  reply_ephemeral: "Répondre en privé (éphémère)",
  send_welcome_dm: "Message privé de bienvenue",
};

export const ALLOWED_ACTIONS: Readonly<Record<TriggerKind, readonly ActionKind[]>> = {
  member_join: ["assign_role", "remove_role", "send_message", "send_embed", "send_welcome_dm"],
  slash_command: ["reply_ephemeral", "send_message", "send_embed", "assign_role", "remove_role"],
  keyword_match: ["send_message", "send_embed", "assign_role", "remove_role"],
  reaction_add: ["assign_role", "remove_role", "send_message", "send_embed"],
};

export const DEFAULT_COOLDOWNS: Readonly<Record<TriggerKind, number>> = {
  member_join: 0,
  slash_command: 3,
  keyword_match: 30,
  reaction_add: 0,
};

export const VARIABLES: ReadonlyArray<{ token: string; label: string }> = [
  { token: "{user}", label: "mention du membre" },
  { token: "{username}", label: "nom du membre" },
  { token: "{server}", label: "nom du serveur" },
  { token: "{member_count}", label: "nombre de membres" },
];

export const TEMPLATES: ReadonlyArray<{ id: TemplateId; label: string; hint: string }> = [
  {
    id: "welcome",
    label: "Bienvenue + Auto-rôle",
    hint: "Accueille chaque arrivée dans un salon, en message privé, et donne le rôle « Membre ».",
  },
  { id: "rules", label: "Commande /regles", hint: "Une commande /regles qui répond en privé avec les règles du serveur." },
  {
    id: "reaction_roles",
    label: "Rôles par réaction",
    hint: `Publie un message : réagir avec ${REACTION_EMOJI} donne le rôle « Abonné », retirer la réaction le reprend.`,
  },
];

function inert(raw: string): string {
  return [...raw].filter((char) => !"@<>`".includes(char) && char.charCodeAt(0) >= 0x20).join("");
}

export function previewText(template: string, sample: Sample): string {
  const values: Record<string, string> = {
    user: `@${inert(sample.username)}`,
    username: inert(sample.username),
    server: inert(sample.server),
    member_count: String(sample.memberCount),
  };
  return template.replace(/\{([a-z_]+)\}/g, (whole, name: string) => values[name] ?? whole).trim();
}

export function welcomeTemplate(channelId: Id, roleId: Id): AutomationBody {
  return {
    name: "Bienvenue + Auto-rôle",
    enabled: true,
    trigger: { type: "member_join" },
    actions: [
      { type: "assign_role", role_id: roleId },
      { type: "send_message", channel_id: channelId, content: "Bienvenue {user} sur {server} ! Nous sommes désormais {member_count}." },
      { type: "send_welcome_dm", content: "Bonjour {username}, bienvenue sur {server} ! Pensez à lire les règles avec /regles." },
    ],
    cooldown_secs: 0,
  };
}

export function rulesTemplate(name = "regles"): AutomationBody {
  return {
    name: `Commande /${name}`,
    enabled: true,
    trigger: { type: "slash_command", name, description: "Affiche les règles du serveur" },
    actions: [{ type: "reply_ephemeral", content: RULES_TEXT }],
    cooldown_secs: DEFAULT_COOLDOWNS.slash_command,
  };
}

export function reactionPrompt(roleName: string): string {
  return `Réagissez avec ${REACTION_EMOJI} pour obtenir le rôle « ${roleName} ». Retirez la réaction pour le rendre.`;
}

export function reactionRolesTemplate(channelId: Id, messageId: Id, roleId: Id): AutomationBody {
  return {
    name: "Rôles par réaction",
    enabled: true,
    trigger: { type: "reaction_add", channel_id: channelId, message_id: messageId, emoji: REACTION_EMOJI, remove_on_unreact: true },
    actions: [{ type: "assign_role", role_id: roleId }],
    cooldown_secs: 0,
  };
}

export function parseMessageRef(raw: string): { channelId: Id | null; messageId: Id } | null {
  const trimmed = raw.trim();
  if (/^\d{1,20}$/.test(trimmed)) {
    return { channelId: null, messageId: trimmed };
  }
  const linked = /\/channels\/(?:\d{1,20}|@me)\/(\d{1,20})\/(\d{1,20})\/?$/.exec(trimmed);
  return linked === null ? null : { channelId: linked[1] ?? null, messageId: linked[2] ?? "" };
}

function blankAction(type: ActionKind): ActionDraft {
  return { type, roleId: "", channelId: "", content: "", title: "", description: "", color: "#5865f2" };
}

export function emptyAction(type: ActionKind): ActionDraft {
  return blankAction(type);
}

export function emptyDraft(trigger: TriggerKind): AutomationDraft {
  const first: ActionKind = trigger === "slash_command" ? "reply_ephemeral" : trigger === "reaction_add" ? "assign_role" : "send_message";
  return {
    name: "",
    enabled: true,
    cooldown: DEFAULT_COOLDOWNS[trigger],
    trigger,
    commandName: "",
    commandDescription: "",
    keywords: "",
    keywordChannel: "",
    reactionChannel: "",
    reactionMessage: "",
    emoji: REACTION_EMOJI,
    removeOnUnreact: true,
    actions: [blankAction(first)],
  };
}

function hexColor(color: number | undefined): string {
  return `#${(color ?? 0x5865f2).toString(16).padStart(6, "0")}`;
}

export function draftOf(automation: Automation): AutomationDraft {
  const draft = emptyDraft(automation.trigger.type);
  const trigger = automation.trigger;
  if (trigger.type === "slash_command") {
    draft.commandName = trigger.name;
    draft.commandDescription = trigger.description;
  } else if (trigger.type === "keyword_match") {
    draft.keywords = trigger.keywords.join("\n");
    draft.keywordChannel = trigger.channel_id ?? "";
  } else if (trigger.type === "reaction_add") {
    draft.reactionChannel = trigger.channel_id;
    draft.reactionMessage = trigger.message_id;
    draft.emoji = trigger.emoji;
    draft.removeOnUnreact = trigger.remove_on_unreact !== false;
  }
  return {
    ...draft,
    name: automation.name,
    enabled: automation.enabled,
    cooldown: automation.cooldown_secs,
    actions: automation.actions.map((action) => {
      const shaped = blankAction(action.type);
      if (action.type === "assign_role" || action.type === "remove_role") {
        shaped.roleId = action.role_id;
      } else if (action.type === "send_message") {
        shaped.channelId = action.channel_id ?? "";
        shaped.content = action.content;
      } else if (action.type === "send_embed") {
        shaped.channelId = action.channel_id ?? "";
        shaped.title = action.title;
        shaped.description = action.description ?? "";
        shaped.color = hexColor(action.color);
      } else {
        shaped.content = action.content;
      }
      return shaped;
    }),
  };
}

function needsText(action: ActionDraft): boolean {
  return action.type === "send_message" || action.type === "reply_ephemeral" || action.type === "send_welcome_dm";
}

export function draftIssue(draft: AutomationDraft): string | null {
  if (draft.name.trim() === "" || draft.name.trim().length > 100) {
    return "Donnez un nom de 1 à 100 caractères à l'automatisation.";
  }
  if (draft.trigger === "slash_command") {
    if (!/^[a-z0-9_-]{1,32}$/.test(draft.commandName)) {
      return "Le nom de la commande tient en 1 à 32 lettres minuscules, chiffres, « - » ou « _ ».";
    }
    if (draft.commandDescription.trim() === "" || draft.commandDescription.trim().length > 100) {
      return "La commande a besoin d'une description de 1 à 100 caractères.";
    }
  }
  if (draft.trigger === "keyword_match") {
    const words = draft.keywords.split("\n").map((word) => word.trim()).filter((word) => word !== "");
    if (words.length === 0 || words.length > 10 || words.some((word) => word.length > 60)) {
      return "Indiquez 1 à 10 mots-clés de 60 caractères au plus, un par ligne.";
    }
    if (draft.cooldown < KEYWORD_COOLDOWN_MIN) {
      return `Une règle par mot-clé attend au moins ${KEYWORD_COOLDOWN_MIN} secondes entre deux réponses.`;
    }
  }
  if (draft.trigger === "reaction_add") {
    if (draft.reactionChannel === "" || parseMessageRef(draft.reactionMessage) === null) {
      return "Choisissez le salon et collez le lien ou l'identifiant du message ciblé.";
    }
    if (draft.emoji.trim() === "") {
      return "Choisissez l'emoji de la réaction.";
    }
  }
  if (!Number.isInteger(draft.cooldown) || draft.cooldown < 0 || draft.cooldown > COOLDOWN_MAX) {
    return `Le délai entre deux déclenchements va de 0 à ${COOLDOWN_MAX} secondes.`;
  }
  if (draft.actions.length === 0 || draft.actions.length > ACTIONS_MAX) {
    return `Une automatisation enchaîne 1 à ${ACTIONS_MAX} actions.`;
  }
  for (const action of draft.actions) {
    if (!ALLOWED_ACTIONS[draft.trigger].includes(action.type)) {
      return `« ${ACTION_LABELS[action.type]} » n'est pas disponible pour ce déclencheur.`;
    }
    if ((action.type === "assign_role" || action.type === "remove_role") && action.roleId === "") {
      return "Choisissez le rôle de chaque action sur les rôles.";
    }
    if (needsText(action) && (action.content.trim() === "" || action.content.length > TEXT_MAX)) {
      return `Chaque message tient en 1 à ${TEXT_MAX} caractères.`;
    }
    if (action.type === "send_embed" && (action.title.trim() === "" || action.title.length > 256)) {
      return "Chaque embed a besoin d'un titre de 1 à 256 caractères.";
    }
    if ((action.type === "send_message" || action.type === "send_embed") && draft.trigger === "member_join" && action.channelId === "") {
      return "Choisissez le salon où publier le message de bienvenue.";
    }
  }
  if (draft.trigger === "slash_command" && !draft.actions.some((action) => ["reply_ephemeral", "send_message", "send_embed"].includes(action.type))) {
    return "Une commande doit répondre : ajoutez une réponse, un message ou un embed.";
  }
  return null;
}

function triggerOf(draft: AutomationDraft): AutomationTrigger {
  if (draft.trigger === "slash_command") {
    return { type: "slash_command", name: draft.commandName, description: draft.commandDescription.trim() };
  }
  if (draft.trigger === "keyword_match") {
    const keywords = draft.keywords.split("\n").map((word) => word.trim()).filter((word) => word !== "");
    return draft.keywordChannel === ""
      ? { type: "keyword_match", keywords }
      : { type: "keyword_match", channel_id: draft.keywordChannel, keywords };
  }
  if (draft.trigger === "reaction_add") {
    const reference = parseMessageRef(draft.reactionMessage);
    return {
      type: "reaction_add",
      channel_id: reference?.channelId ?? draft.reactionChannel,
      message_id: reference?.messageId ?? "",
      emoji: draft.emoji.trim(),
      remove_on_unreact: draft.removeOnUnreact,
    };
  }
  return { type: "member_join" };
}

function actionOf(action: ActionDraft): AutomationAction {
  const channel = action.channelId === "" ? {} : { channel_id: action.channelId };
  switch (action.type) {
    case "assign_role":
    case "remove_role":
      return { type: action.type, role_id: action.roleId };
    case "send_message":
      return { type: "send_message", ...channel, content: action.content.trim() };
    case "send_embed":
      return {
        type: "send_embed",
        ...channel,
        title: action.title.trim(),
        description: action.description.trim(),
        color: Number.parseInt(action.color.replace(/^#/, ""), 16) || 0,
      };
    case "reply_ephemeral":
    case "send_welcome_dm":
      return { type: action.type, content: action.content.trim() };
  }
}

export function bodyOf(draft: AutomationDraft): AutomationBody {
  return {
    name: draft.name.trim(),
    enabled: draft.enabled,
    trigger: triggerOf(draft),
    actions: draft.actions.map(actionOf),
    cooldown_secs: draft.cooldown,
  };
}

export function triggerSummary(trigger: AutomationTrigger, channelName: (id: Id) => string): string {
  switch (trigger.type) {
    case "member_join":
      return "À chaque nouveau membre";
    case "slash_command":
      return `/${trigger.name} · ${trigger.description}`;
    case "keyword_match":
      return `${trigger.keywords.map((word) => `« ${word} »`).join(", ")} ${trigger.channel_id === undefined ? "dans tous les salons" : `dans #${channelName(trigger.channel_id)}`}`;
    case "reaction_add":
      return `${trigger.emoji} sur un message de #${channelName(trigger.channel_id)}${trigger.remove_on_unreact === false ? "" : ", retiré avec la réaction"}`;
  }
}

export function actionSummary(action: AutomationAction, roleName: (id: Id) => string, channelName: (id: Id) => string): string {
  switch (action.type) {
    case "assign_role":
      return `donne @${roleName(action.role_id)}`;
    case "remove_role":
      return `retire @${roleName(action.role_id)}`;
    case "send_message":
      return action.channel_id === undefined ? "répond dans le salon" : `écrit dans #${channelName(action.channel_id)}`;
    case "send_embed":
      return action.channel_id === undefined ? "publie un embed" : `publie un embed dans #${channelName(action.channel_id)}`;
    case "reply_ephemeral":
      return "répond en privé";
    case "send_welcome_dm":
      return "envoie un message privé";
  }
}

export function cooldownLabel(seconds: number): string {
  if (seconds === 0) {
    return "sans délai";
  }
  if (seconds < 60) {
    return `${seconds} s entre deux déclenchements`;
  }
  return `${Math.round(seconds / 60)} min entre deux déclenchements`;
}
