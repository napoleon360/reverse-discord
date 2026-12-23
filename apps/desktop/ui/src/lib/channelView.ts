import type { StartIconName } from "./startIcons";

export type ChannelShape = {
  kind: string;
  stage?: boolean;
  is_announcement?: boolean;
  is_temp_voice_generator?: boolean;
};

const VIEW_BIT = 1;

export function channelGlyph(channel: ChannelShape): StartIconName {
  if (channel.stage === true) {
    return "radio";
  }
  if (channel.kind === "voice") {
    return "volume";
  }
  if (channel.kind === "forum") {
    return "forum";
  }
  if (channel.kind === "media") {
    return "image";
  }
  return channel.is_announcement === true ? "megaphone" : "hash";
}

export function kindLabel(channel: ChannelShape): string {
  if (channel.kind === "category") {
    return "la catégorie";
  }
  if (channel.stage === true) {
    return "la conférence";
  }
  if (channel.kind === "voice") {
    return channel.is_temp_voice_generator === true ? "le salon « Rejoindre pour créer »" : "le salon vocal";
  }
  return channel.is_announcement === true ? "le salon d'annonces" : "le salon";
}

export function ofArticle(label: string): string {
  if (label.startsWith("le ")) {
    return `du ${label.slice(3)}`;
  }
  if (label.startsWith("les ")) {
    return `des ${label.slice(4)}`;
  }
  return `de ${label}`;
}

export function previewHides(channels: Record<string, number> | null, channelId: string): boolean {
  return channels !== null && ((channels[channelId] ?? 0) & VIEW_BIT) === 0;
}

export function mayEditVoiceStatus(input: {
  stage: boolean;
  seated: boolean;
  speaks: boolean;
  manages: boolean;
  owner: boolean;
}): boolean {
  return !input.stage && (input.manages || input.owner || (input.seated && input.speaks));
}
