import type { Attachment, Id, ThreadInfo } from "./api";

export type ForumSort = "activity" | "created";
export type ForumLayout = "cards" | "list";

export type ForumTag = {
  id: Id;
  channel_id: Id;
  name: string;
  emoji?: string | null;
  moderated: boolean;
  position: number;
};

export type ForumInfo = { channel_id: Id; auto_archive_secs: number; tags: ForumTag[]; require_tag?: boolean };

export type ForumPost = {
  thread: ThreadInfo;
  tag_ids: Id[];
  pinned: boolean;
  locked: boolean;
  last_activity_at: number;
  preview: string;
  attachment_count: number;
  cover?: Attachment;
  media_count?: number;
  spoiler?: boolean;
};

export type ForumFilter = { tags: Id[]; search: string; sort: ForumSort; archived: boolean };

export const FORUM_SORTS: readonly { value: ForumSort; label: string }[] = [
  { value: "activity", label: "Activité récente" },
  { value: "created", label: "Date de création" },
];

export const AUTO_ARCHIVE_CHOICES: readonly { value: number; label: string }[] = [
  { value: 86_400, label: "1 jour" },
  { value: 259_200, label: "3 jours" },
  { value: 604_800, label: "7 jours" },
];

export const FORUM_TITLE_MAX = 100;
export const FORUM_TAG_MAX = 20;
export const FORUM_POST_TAGS_MAX = 5;
export const FORUM_PAGE = 25;
export const DEFAULT_FILTER: ForumFilter = { tags: [], search: "", sort: "activity", archived: false };
export const LAYOUT_KEY = "rcord.forumLayout";

export function postsQuery(filter: ForumFilter, offset: number, limit = FORUM_PAGE): string {
  const params = new URLSearchParams();
  if (filter.tags.length > 0) {
    params.set("tags", filter.tags.join(","));
  }
  const search = filter.search.trim();
  if (search !== "") {
    params.set("q", search.slice(0, 100));
  }
  params.set("sort", filter.sort);
  params.set("archived", String(filter.archived));
  params.set("limit", String(limit));
  if (offset > 0) {
    params.set("offset", String(offset));
  }
  return params.toString();
}

export function toggleTag(selected: readonly Id[], tagId: Id): Id[] {
  return selected.includes(tagId) ? selected.filter((id) => id !== tagId) : [...selected, tagId];
}

export function matchesFilter(post: ForumPost, filter: ForumFilter): boolean {
  if (post.thread.archived !== filter.archived) {
    return false;
  }
  if (filter.tags.length > 0 && !post.tag_ids.some((id) => filter.tags.includes(id))) {
    return false;
  }
  const search = filter.search.trim().toLowerCase();
  return search === "" || post.thread.name.toLowerCase().includes(search);
}

function lastId(post: ForumPost): bigint {
  const raw = post.thread.last_message_id ?? post.thread.starter_message_id ?? post.thread.id;
  try {
    return BigInt(raw);
  } catch {
    return 0n;
  }
}

function threadId(post: ForumPost): bigint {
  try {
    return BigInt(post.thread.id);
  } catch {
    return 0n;
  }
}

export function comparePosts(sort: ForumSort): (left: ForumPost, right: ForumPost) => number {
  return (left, right) => {
    if (left.pinned !== right.pinned) {
      return left.pinned ? -1 : 1;
    }
    if (sort === "activity" && left.last_activity_at !== right.last_activity_at) {
      return right.last_activity_at - left.last_activity_at;
    }
    const [a, b] = sort === "activity" ? [lastId(left), lastId(right)] : [threadId(left), threadId(right)];
    return a === b ? 0 : a > b ? -1 : 1;
  };
}

export function mergePost(posts: readonly ForumPost[], post: ForumPost, filter: ForumFilter): ForumPost[] {
  const rest = posts.filter((entry) => entry.thread.id !== post.thread.id);
  const next = matchesFilter(post, filter) ? [...rest, post] : rest;
  return next.sort(comparePosts(filter.sort));
}

export function activityLabel(seconds: number, nowMs: number): string {
  const elapsed = Math.max(0, Math.floor(nowMs / 1000) - seconds);
  if (elapsed < 60) {
    return "à l'instant";
  }
  if (elapsed < 3_600) {
    return `il y a ${Math.floor(elapsed / 60)} min`;
  }
  if (elapsed < 86_400) {
    return `il y a ${Math.floor(elapsed / 3_600)} h`;
  }
  const days = Math.floor(elapsed / 86_400);
  return `il y a ${days} jour${days > 1 ? "s" : ""}`;
}

export const TAG_REQUIRED = "Choisissez au moins un tag : ce salon en demande un sur chaque publication.";

export const FORUM_REFUSALS: Partial<Record<number, string>> = {
  40138: "Ajoutez au moins une image ou une vidéo : c'est obligatoire dans un salon Médias.",
  40139: TAG_REQUIRED,
};

export function postDraftIssue(title: string, content: string, files: number, tags: number): string | null {
  const trimmed = title.trim();
  if (trimmed === "") {
    return "Donnez un titre au post";
  }
  if ([...trimmed].length > FORUM_TITLE_MAX) {
    return `Le titre fait au plus ${FORUM_TITLE_MAX} caractères`;
  }
  if (content.trim() === "" && files === 0) {
    return "Écrivez un premier message ou joignez un fichier";
  }
  if (tags > FORUM_POST_TAGS_MAX) {
    return `Un post porte au plus ${FORUM_POST_TAGS_MAX} tags`;
  }
  return null;
}

export function tagDraftIssue(name: string, tags: readonly ForumTag[], editing: Id | null): string | null {
  const trimmed = name.trim();
  if (trimmed === "" || [...trimmed].length > FORUM_TAG_MAX) {
    return `Un tag fait entre 1 et ${FORUM_TAG_MAX} caractères`;
  }
  if (tags.some((tag) => tag.id !== editing && tag.name === trimmed)) {
    return "Un autre tag porte déjà ce nom";
  }
  return null;
}

export function readLayout(stored: string | null): ForumLayout {
  return stored === "list" ? "list" : "cards";
}

export type MediaBadge = "video" | "gif" | "multiple";

export type GalleryKey = "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown" | "Home" | "End";

export const MEDIA_ACCEPT = "image/*,video/*";
export const MEDIA_FILES_MAX = 10;

const GALLERY_KEYS: readonly string[] = ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"];

export function isMediaType(contentType: string | null | undefined): boolean {
  const kind = (contentType ?? "").toLowerCase();
  return kind.startsWith("image/") || kind.startsWith("video/");
}

export function isVideo(attachment: Pick<Attachment, "content_type"> | null | undefined): boolean {
  return (attachment?.content_type ?? "").toLowerCase().startsWith("video/");
}

export function mediaBadges(post: Pick<ForumPost, "cover" | "media_count">): MediaBadge[] {
  const badges: MediaBadge[] = [];
  const cover = post.cover;
  if (isVideo(cover)) {
    badges.push("video");
  } else if ((cover?.content_type ?? "").toLowerCase() === "image/gif" || cover?.animated === true) {
    badges.push("gif");
  }
  if ((post.media_count ?? 0) > 1) {
    badges.push("multiple");
  }
  return badges;
}

export function badgeLabel(badge: MediaBadge, count: number): string {
  if (badge === "video") {
    return "Vidéo";
  }
  if (badge === "gif") {
    return "GIF";
  }
  return `${count} médias`;
}

export function replyWord(count: number): string {
  return count > 1 ? "réponses" : "réponse";
}

export function isGalleryKey(key: string): key is GalleryKey {
  return GALLERY_KEYS.includes(key);
}

export function neighbour(index: number, key: GalleryKey, columns: number, count: number): number {
  if (count <= 0) {
    return -1;
  }
  const width = Math.max(1, Math.floor(columns));
  const moves: Record<GalleryKey, number> = {
    ArrowLeft: index - 1,
    ArrowRight: index + 1,
    ArrowUp: index - width,
    ArrowDown: index + width,
    Home: 0,
    End: count - 1,
  };
  return Math.min(Math.max(moves[key], 0), count - 1);
}

export function adjacentPost(posts: readonly ForumPost[], threadId: Id | null, step: 1 | -1): ForumPost | null {
  const index = posts.findIndex((post) => post.thread.id === threadId);
  if (index < 0) {
    return null;
  }
  return posts[index + step] ?? null;
}

export function featured(posts: readonly ForumPost[]): { pinned: ForumPost[]; rest: ForumPost[] } {
  return {
    pinned: posts.filter((post) => post.pinned),
    rest: posts.filter((post) => !post.pinned),
  };
}

export function mediaDraftIssue(
  files: readonly Pick<File, "type">[],
  title: string,
  tags: number,
  requireTag: boolean,
): string | null {
  if (!files.some((file) => isMediaType(file.type))) {
    return "Ajoutez au moins une image ou une vidéo.";
  }
  if (files.length > MEDIA_FILES_MAX) {
    return `Une publication porte au plus ${MEDIA_FILES_MAX} fichiers.`;
  }
  if ([...title.trim()].length > FORUM_TITLE_MAX) {
    return `Le titre fait au plus ${FORUM_TITLE_MAX} caractères.`;
  }
  if (tags > FORUM_POST_TAGS_MAX) {
    return `Une publication porte au plus ${FORUM_POST_TAGS_MAX} tags.`;
  }
  if (requireTag && tags === 0) {
    return TAG_REQUIRED;
  }
  return null;
}
