import type { LayoutComponent } from "./appTypes";

type MediaRef = { url: string } | undefined;

type EmbedMedia = {
  thumbnail?: MediaRef;
  image?: MediaRef;
  author?: { icon_url?: string };
  footer?: { icon_url?: string };
};

const ATTACHMENT_PATH = "/api/v1/attachments/";
const FILE_SCHEME = "attachment://";

export function embeddedFileUrls(embeds: readonly EmbedMedia[] | undefined): string[] {
  return (embeds ?? []).flatMap((embed) =>
    [embed.thumbnail?.url, embed.image?.url, embed.author?.icon_url, embed.footer?.icon_url].filter(
      (url): url is string => url !== undefined && url.startsWith(ATTACHMENT_PATH),
    ),
  );
}

export function citedFile<T extends { filename: string }>(files: readonly T[], url: string): T | undefined {
  return url.startsWith(FILE_SCHEME) ? files.find((file) => file.filename === url.slice(FILE_SCHEME.length)) : undefined;
}

function citedUrls(node: LayoutComponent): string[] {
  switch (node.type) {
    case "container":
      return node.components.flatMap(citedUrls);
    case "section":
      return node.accessory.type === "thumbnail" ? [node.accessory.media.url] : [];
    case "media_gallery":
      return node.items.map((item) => item.media.url);
    case "file":
      return [node.file.url];
    default:
      return [];
  }
}

export function visibleAttachments<T extends { url: string; filename: string }>(
  attachments: readonly T[],
  embeds: readonly EmbedMedia[] | undefined,
  layout: readonly LayoutComponent[] = [],
): T[] {
  const shown = new Set(embeddedFileUrls(embeds));
  for (const url of layout.flatMap(citedUrls)) {
    shown.add(citedFile(attachments, url)?.url ?? url);
  }
  return attachments.filter((attachment) => !shown.has(attachment.url));
}

const ROOM: Record<string, number> = { section: 88, media_gallery: 240, separator: 17 };

export function layoutRoom(layout: readonly LayoutComponent[]): number {
  return layout.reduce(
    (total, node) => total + (node.type === "container" ? 28 + layoutRoom(node.components) : (ROOM[node.type] ?? 44)),
    0,
  );
}

export function attachmentAlt(attachment: { filename: string; description?: string | null }): string {
  const described = attachment.description?.trim() ?? "";
  return described === "" ? attachment.filename : described;
}
