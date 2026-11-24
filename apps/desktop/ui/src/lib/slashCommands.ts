import { get, writable } from "svelte/store";
import { ApiError } from "./api";
import type { Id } from "./api";
import type { AvailableCommand } from "./appTypes";
import { INTERACTION_WAIT_MS, commandOptions, findCommand } from "./botKit";
import { guildCommands, pressComponent, runCommand } from "./botsApi";
import { onDispatch } from "./panels";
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
const fetchedAt = new Map<Id, number>();
const inflight = new Map<Id, Promise<AvailableCommand[] | null>>();
const timers = new Map<Id, ReturnType<typeof setTimeout>>();

export const commandLists = writable<Record<Id, AvailableCommand[]>>({});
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
    return error.message;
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
  const loading = guildCommands(guildId)
    .then((listed) => {
      fetchedAt.set(guildId, Date.now());
      commandLists.update((lists) => ({ ...lists, [guildId]: listed }));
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

function track(entry: PendingInteraction): void {
  pendingInteractions.update((listed) => [...listed.filter((known) => known.id !== entry.id), entry]);
  timers.set(
    entry.id,
    setTimeout(() => {
      const still = get(pendingInteractions).some((known) => known.id === entry.id);
      settle(entry.id);
      if (still) {
        pushToast({
          title: `${entry.label} n'a pas répondu`,
          body: "L'application n'a pas répondu à temps (5 secondes).",
          tone: "info",
          action: null,
        });
      }
    }, INTERACTION_WAIT_MS),
  );
}

export async function runSlash(guildId: Id, channelId: Id, content: string): Promise<SlashOutcome> {
  const commands = await commandsFor(guildId);
  if (commands === null) {
    return { kind: "unloaded", message: "Les commandes du serveur n'ont pas pu être chargées, réessayez." };
  }
  const command = findCommand(commands, content);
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

export async function press(
  channelId: Id,
  messageId: Id,
  customId: string,
  values: string[],
  label: string,
): Promise<string | null> {
  try {
    const accepted = await pressComponent(channelId, messageId, customId, values);
    track({ id: accepted.id, label, channelId, messageId, customId });
    return null;
  } catch (error) {
    return failure(error);
  }
}

onDispatch((event, payload) => {
  if (event === "APPLICATION_COMMANDS_UPDATE" || event === "GUILD_AUTOMATIONS_UPDATE") {
    const guildId = typeof payload.guild_id === "string" ? payload.guild_id : null;
    if (guildId !== null) {
      fetchedAt.delete(guildId);
      void commandsFor(guildId, true);
    }
    return;
  }
  if (event !== "MESSAGE_CREATE" && event !== "MESSAGE_UPDATE") {
    return;
  }
  const app = typeof payload.app === "object" && payload.app !== null ? (payload.app as Record<string, unknown>) : null;
  const interaction =
    app !== null && typeof app.interaction === "object" && app.interaction !== null
      ? (app.interaction as Record<string, unknown>)
      : null;
  const interactionId = typeof interaction?.id === "string" ? interaction.id : null;
  const messageId = typeof payload.id === "string" ? payload.id : null;
  for (const entry of get(pendingInteractions)) {
    const answered = entry.id === interactionId || (event === "MESSAGE_UPDATE" && entry.messageId === messageId);
    if (answered) {
      settle(entry.id);
    }
  }
});
