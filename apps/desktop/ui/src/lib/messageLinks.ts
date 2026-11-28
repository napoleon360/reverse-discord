export type MessageLinkTarget = { guildId: string | null; channelId: string; messageId: string };

export type ChannelLinkTarget = { guildId: string; channelId: string };

const PATH = /^\/channels\/(@me|\d{1,20})\/(\d{1,20})\/(\d{1,20})\/?$/;
const CHANNEL_PATH = /^\/channels\/(\d{1,20})\/(\d{1,20})\/?$/;

export function channelPathTarget(pathname: string): ChannelLinkTarget | null {
  const found = CHANNEL_PATH.exec(pathname);
  return found === null ? null : { guildId: found[1], channelId: found[2] };
}

export function messagePathTarget(pathname: string): MessageLinkTarget | null {
  const found = PATH.exec(pathname);
  if (found === null) {
    return null;
  }
  return { guildId: found[1] === "@me" ? null : found[1], channelId: found[2], messageId: found[3] };
}

export function messageLink(
  server: string,
  guildId: string | null,
  channelId: string,
  messageId: string,
): string {
  return `${server.replace(/\/+$/, "")}/channels/${guildId ?? "@me"}/${channelId}/${messageId}`;
}

export function messageLinkTarget(link: string, server: string): MessageLinkTarget | null {
  let url: URL;
  let home: URL;
  try {
    url = new URL(link.trim());
    home = new URL(server);
  } catch {
    return null;
  }
  if ((url.protocol !== "http:" && url.protocol !== "https:") || url.origin !== home.origin) {
    return null;
  }
  return messagePathTarget(url.pathname);
}
