type MediaRef = { url: string } | undefined;

type EmbedMedia = {
  thumbnail?: MediaRef;
  image?: MediaRef;
  author?: { icon_url?: string };
  footer?: { icon_url?: string };
};

const ATTACHMENT_PATH = "/api/v1/attachments/";

export function embeddedFileUrls(embeds: readonly EmbedMedia[] | undefined): string[] {
  return (embeds ?? []).flatMap((embed) =>
    [embed.thumbnail?.url, embed.image?.url, embed.author?.icon_url, embed.footer?.icon_url].filter(
      (url): url is string => url !== undefined && url.startsWith(ATTACHMENT_PATH),
    ),
  );
}

export function visibleAttachments<T extends { url: string }>(
  attachments: readonly T[],
  embeds: readonly EmbedMedia[] | undefined,
): T[] {
  const shown = new Set(embeddedFileUrls(embeds));
  return attachments.filter((attachment) => !shown.has(attachment.url));
}

export function attachmentAlt(attachment: { filename: string; description?: string | null }): string {
  const described = attachment.description?.trim() ?? "";
  return described === "" ? attachment.filename : described;
}
