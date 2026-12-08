import { get } from "svelte/store";
import type { ChannelLinkTarget, MessageLinkTarget } from "./messageLinks";
import { app, revealDmMessage, revealMessage, selectChannel, selectGuild, showLatestMessages } from "./store";
import { showLatestDmMessages } from "./sharedActions";

const UNKNOWN_PLACE = "Ce lien mène à un message auquel vous n'avez pas accès";
const UNKNOWN_MESSAGE = "Le message lié est introuvable : il a peut-être été supprimé";
const UNKNOWN_CHANNEL = "Ce lien mène à un salon auquel vous n'avez pas accès";

function fail(message: string): false {
  app.update((state) => ({ ...state, error: message }));
  return false;
}

async function followDirect(dmId: string, messageId: string): Promise<boolean> {
  if (!get(app).dms.some((entry) => entry.id === dmId)) {
    return fail(UNKNOWN_PLACE);
  }
  await revealDmMessage(dmId, messageId);
  const after = get(app);
  if (after.dmMessages.some((message) => message.id === messageId)) {
    return true;
  }
  if (after.activeDmId === dmId && after.dmMessages.length === 0) {
    await showLatestDmMessages();
  }
  return fail(UNKNOWN_MESSAGE);
}

export async function followChannelLink(target: ChannelLinkTarget): Promise<boolean> {
  if (get(app).user === null) {
    return false;
  }
  if (!get(app).guilds.some((guild) => guild.id === target.guildId)) {
    return fail(UNKNOWN_CHANNEL);
  }
  await selectGuild(target.guildId);
  const opened = get(app);
  const channel = opened.channels.find((entry) => entry.id === target.channelId);
  if (opened.activeGuildId !== target.guildId || channel === undefined || channel.kind === "category") {
    return fail(UNKNOWN_CHANNEL);
  }
  await selectChannel(target.channelId);
  return true;
}

export function followLink(target: MessageLinkTarget | ChannelLinkTarget): Promise<boolean> {
  return "messageId" in target ? followMessageLink(target) : followChannelLink(target);
}

export async function followMessageLink(target: MessageLinkTarget): Promise<boolean> {
  const guildId = target.guildId;
  if (get(app).user === null) {
    return false;
  }
  if (guildId === null) {
    return followDirect(target.channelId, target.messageId);
  }
  if (!get(app).guilds.some((guild) => guild.id === guildId)) {
    return fail(UNKNOWN_PLACE);
  }
  await selectGuild(guildId);
  const opened = get(app);
  const channel = opened.channels.find((entry) => entry.id === target.channelId);
  if (opened.activeGuildId !== guildId || channel === undefined || channel.kind !== "text") {
    return fail(UNKNOWN_PLACE);
  }
  await revealMessage(guildId, target.channelId, target.messageId);
  const after = get(app);
  if (after.messages.some((message) => message.id === target.messageId)) {
    return true;
  }
  if (after.activeChannelId === target.channelId && after.messages.length === 0) {
    await showLatestMessages();
  }
  return fail(UNKNOWN_MESSAGE);
}
