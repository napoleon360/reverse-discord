import { mount, unmount } from "svelte";
import { get, writable } from "svelte/store";
import { ApiError } from "./api";
import type { Id } from "./api";
import type { AvailableCommand, CommandChoice, ModalCreate, ModalValue, OptionValue } from "./appTypes";
import { isSlashCommand } from "./appTypes";
import { USER_APPLICATIONS_UPDATE, refusedAnswer } from "./personalApps";
import { INTERACTION_WAIT_MS, commandOptions, contextCommands, findCommand } from "./botKit";
import {
  autocompleteCommand,
  dmCommands,
  guildCommands,
  pressComponent,
  runCommand,
  runContextCommand,
  submitModal,
} from "./botsApi";
import { answerTrace, readModal, scopedDm } from "./interactionTrace";
import { onDispatch } from "./panels";
import { describe } from "./store";
import { pushToast } from "./toasts";

export type PendingInteraction = {
  id: Id;
  label: string;
  channelId: Id;
  messageId: Id | null;
  customId: string | null;
};

export type SlashOutcome =
  | { kind: "none" }
  | { kind: "sent" }
  | { kind: "error"; message: string }
  | { kind: "unloaded"; message: string };

const CACHE_MS = 60_000;

function fetchCommands(scope: string): Promise<AvailableCommand[]> {
  const dmId = scopedDm(scope);
  return dmId === null ? guildCommands(scope) : dmCommands(dmId);
}
const fetchedAt = new Map<Id, number>();
const inflight = new Map<Id, Promise<AvailableCommand[] | null>>();
const timers = new Map<Id, ReturnType<typeof setTimeout>>();

export const commandLists = writable<Record<Id, AvailableCommand[]>>({});
export const contextLists = writable<Record<Id, AvailableCommand[]>>({});

export type ContextTarget = { kind: "user"; userId: Id } | { kind: "message"; messageId: Id };

export { contextCommands };
export const pendingInteractions = writable<PendingInteraction[]>([]);

function failure(error: unknown): string {
  if (error instanceof ApiError) {
    if (error.code === 40041) {
      return "L'application n'est pas connectée pour le moment.";
    }
    if (error.code === 40045) {
      return "L'application ne voit pas ce salon.";
    }
    if (error.code === 40053) {
      return "Cette commande vient d'être utilisée, réessayez dans quelques secondes.";
    }
    if (error.code === 40090) {
      return error.message;
    }
    if (error.code === 40199) {
      return "Seule la personne qui a lancé cette commande peut utiliser ses boutons et ses menus.";
    }
    if (error.status === 429) {
      return "Trop de requêtes, réessayez dans un instant.";
    }
    if (error.status === 404) {
      return "Cette commande n'est plus disponible.";
    }
    return describe(error);
  }
  return "L'interaction n'a pas pu être envoyée.";
}

export async function commandsFor(guildId: Id, force = false): Promise<AvailableCommand[] | null> {
  const fresh = (fetchedAt.get(guildId) ?? 0) + CACHE_MS > Date.now();
  const known = get(commandLists)[guildId];
  if (!force && fresh && known !== undefined) {
    return known;
  }
  const running = inflight.get(guildId);
  if (running !== undefined) {
    return running;
  }
  const loading = fetchCommands(guildId)
    .then((received) => {
      const listed = received.filter(isSlashCommand);
      fetchedAt.set(guildId, Date.now());
      commandLists.update((lists) => ({ ...lists, [guildId]: listed }));
      contextLists.update((lists) => ({
        ...lists,
        [guildId]: received.filter((command) => !isSlashCommand(command)),
      }));
      return listed;
    })
    .catch(() => known ?? null)
    .finally(() => inflight.delete(guildId));
  inflight.set(guildId, loading);
  return loading;
}

function settle(id: Id): void {
  const timer = timers.get(id);
  if (timer !== undefined) {
    clearTimeout(timer);
    timers.delete(id);
  }
  pendingInteractions.update((listed) => listed.filter((entry) => entry.id !== id));
}

const EARLY_KEEP_MS = 5_000;
const EARLY_MAX = 16;
const earlyModals = new Map<Id, { modal: ModalCreate; at: number }>();
const earlyAnswers = new Map<Id, number>();
const earlyUpdates = new Map<Id, number>();

function rememberEarly<T>(table: Map<Id, T>, id: Id, value: T, at: (value: T) => number): void {
  const now = Date.now();
  for (const [known, entry] of table) {
    if (now - at(entry) > EARLY_KEEP_MS) {
      table.delete(known);
    }
  }
  while (table.size >= EARLY_MAX) {
    const oldest = table.keys().next().value;
    if (oldest === undefined) {
      break;
    }
    table.delete(oldest);
  }
  table.set(id, value);
}

function waitLabel(waitMs: number): string {
  const seconds = Math.max(1, Math.round(waitMs / 1000));
  return seconds === 1 ? "1 seconde" : `${seconds} secondes`;
}

function track(entry: PendingInteraction, deadlineMs = INTERACTION_WAIT_MS - 500, sentAt = Date.now()): void {
  const answeredAt = earlyAnswers.get(entry.id);
  earlyAnswers.delete(entry.id);
  if (answeredAt !== undefined && Date.now() - answeredAt <= EARLY_KEEP_MS) {
    return;
  }
  const updatedAt = entry.messageId === null ? undefined : earlyUpdates.get(entry.messageId);
  if (entry.messageId !== null && updatedAt !== undefined && updatedAt >= sentAt) {
    earlyUpdates.delete(entry.messageId);
    return;
  }
  const early = earlyModals.get(entry.id);
  earlyModals.delete(entry.id);
  if (early !== undefined && Date.now() - early.at <= EARLY_KEEP_MS) {
    void showModal(early.modal, entry.label, entry.messageId);
    return;
  }
  pendingInteractions.update((listed) => [...listed.filter((known) => known.id !== entry.id), entry]);
  timers.set(
    entry.id,
    setTimeout(() => {
      const still = get(pendingInteractions).some((known) => known.id === entry.id);
      settle(entry.id);
      if (still) {
        pushToast({
          title: `${entry.label} n'a pas répondu`,
          body: `L'application n'a pas répondu à temps (${waitLabel(deadlineMs)}).`,
          tone: "info",
          action: null,
        });
      }
    }, deadlineMs + 500),
  );
}

export async function runContext(
  channelId: Id,
  command: AvailableCommand,
  target: ContextTarget,
): Promise<string | null> {
  try {
    const accepted =
      target.kind === "user"
        ? await runContextCommand(channelId, command.id, "user_command", target.userId)
        : await runContextCommand(channelId, command.id, "message_command", target.messageId);
    track(
      {
        id: accepted.id,
        label: command.application_name,
        channelId,
        messageId: null,
        customId: null,
      },
      accepted.deadline_ms > 0 ? accepted.deadline_ms : undefined,
    );
    return null;
  } catch (error) {
    if (error instanceof ApiError && error.status === 403) {
      return "Vous n'avez pas la permission d'utiliser cette commande.";
    }
    if (error instanceof ApiError && error.status === 404) {
      return "Cette commande n'est plus disponible.";
    }
    return failure(error);
  }
}

export async function runSlash(
  guildId: Id,
  channelId: Id,
  content: string,
  chosen: Id | null = null,
): Promise<SlashOutcome> {
  const commands = await commandsFor(guildId);
  if (commands === null) {
    return { kind: "unloaded", message: "Les commandes n'ont pas pu être chargées, réessayez." };
  }
  const command = findCommand(commands, content, chosen);
  if (command === null) {
    return { kind: "none" };
  }
  const rest = content.trim().slice(command.name.length + 1);
  const parsed = commandOptions(command, rest);
  if (!parsed.ok) {
    return { kind: "error", message: parsed.error };
  }
  try {
    const accepted = await runCommand(channelId, command.id, parsed.options);
    if (accepted.completed === true) {
      return { kind: "sent" };
    }
    track({
      id: accepted.id,
      label: command.application_name,
      channelId,
      messageId: null,
      customId: null,
    });
    return { kind: "sent" };
  } catch (error) {
    return { kind: "error", message: failure(error) };
  }
}

let openedModal: { id: Id; handle: ReturnType<typeof mount> } | null = null;

function closeModal(): void {
  if (openedModal !== null) {
    void unmount(openedModal.handle);
    openedModal = null;
  }
}

async function showModal(modal: ModalCreate, label: string, messageId: Id | null): Promise<void> {
  const { default: BotModalDialog } = await import("../components/BotModalDialog.svelte");
  closeModal();
  const submit = async (values: ModalValue[]): Promise<string | null> => {
    const sentAt = Date.now();
    try {
      const accepted = await submitModal(modal.id, values);
      track({ id: accepted.id, label, channelId: modal.channel_id, messageId, customId: null }, undefined, sentAt);
      return null;
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) {
        return "Ce formulaire n'est plus valable, relancez la commande.";
      }
      return failure(error);
    }
  };
  const handle = mount(BotModalDialog, {
    target: document.body,
    props: {
      modal,
      submit,
      settle: () => {
        if (openedModal?.id === modal.id) {
          closeModal();
        }
      },
    },
  });
  openedModal = { id: modal.id, handle };
}

export async function suggestChoices(
  channelId: Id,
  commandId: Id,
  options: OptionValue[],
  focused: string,
): Promise<CommandChoice[]> {
  try {
    return await autocompleteCommand(channelId, commandId, options, focused);
  } catch {
    return [];
  }
}

export async function press(
  channelId: Id,
  messageId: Id,
  customId: string,
  values: string[],
  label: string,
): Promise<string | null> {
  const sentAt = Date.now();
  try {
    const accepted = await pressComponent(channelId, messageId, customId, values);
    track({ id: accepted.id, label, channelId, messageId, customId }, undefined, sentAt);
    return null;
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) {
      return "Ce message n'est plus disponible, relancez la commande.";
    }
    return failure(error);
  }
}

onDispatch((event, payload) => {
  if (event === "INTERACTION_MODAL_CREATE") {
    const modal = readModal(payload);
    if (modal === null) {
      return;
    }
    const entry = get(pendingInteractions).find((known) => known.id === modal.interaction_id);
    if (entry !== undefined) {
      settle(entry.id);
      void showModal(modal, entry.label, entry.messageId);
    } else {
      rememberEarly(earlyModals, modal.interaction_id, { modal, at: Date.now() }, (kept) => kept.at);
    }
    return;
  }
  if (event === "INTERACTION_DEFERRED") {
    const interactionId = typeof payload.interaction_id === "string" ? payload.interaction_id : null;
    if (interactionId !== null) {
      rememberEarly(earlyAnswers, interactionId, Date.now(), (at) => at);
      settle(interactionId);
    }
    return;
  }
  if (event === "INTERACTION_REFUSED") {
    const refused = refusedAnswer(payload);
    if (refused !== null) {
      const label = get(pendingInteractions).find((known) => known.id === refused.interactionId)?.label;
      rememberEarly(earlyAnswers, refused.interactionId, Date.now(), (at) => at);
      settle(refused.interactionId);
      pushToast({
        title: label === undefined ? "Réponse d'application non publiée" : `La réponse de ${label} n'a pas été publiée`,
        body: refused.text,
        tone: "info",
        action: null,
      });
    }
    return;
  }
  if (event === USER_APPLICATIONS_UPDATE) {
    const known = [...fetchedAt.keys()];
    fetchedAt.clear();
    for (const scope of known) {
      void commandsFor(scope, true);
    }
    return;
  }
  if (event === "APPLICATION_COMMANDS_UPDATE" || event === "GUILD_AUTOMATIONS_UPDATE") {
    const guildId = typeof payload.guild_id === "string" ? payload.guild_id : null;
    if (guildId !== null) {
      fetchedAt.delete(guildId);
      void commandsFor(guildId, true);
    }
    for (const scope of [...fetchedAt.keys()]) {
      if (scopedDm(scope) !== null) {
        fetchedAt.delete(scope);
      }
    }
    return;
  }
  const trace = answerTrace(event, payload);
  if (trace === null) {
    return;
  }
  const { interactionId, messageId, updated } = trace;
  if (interactionId !== null) {
    rememberEarly(earlyAnswers, interactionId, Date.now(), (at) => at);
  }
  if (updated && messageId !== null) {
    rememberEarly(earlyUpdates, messageId, Date.now(), (at) => at);
  }
  for (const entry of get(pendingInteractions)) {
    const answered = entry.id === interactionId || (updated && entry.messageId === messageId);
    if (answered) {
      settle(entry.id);
    }
  }
});
