import { get, writable } from "svelte/store";
import { idSegment, request, setUploadMarks, uploadFile } from "./api";
import type { Id } from "./api";
import {
  DEFAULT_FILTER,
  FORUM_PAGE,
  comparePosts,
  mergePost,
  postsQuery,
} from "./forumView";
import type { ForumFilter, ForumInfo, ForumPost, ForumTag } from "./forumView";
import { onDispatch } from "./panels";
import { FORUM_REFUSALS } from "./forumView";
import { attempt } from "./lateActions";
import { app, run } from "./store";

type ForumPage = { posts: ForumPost[]; total: number; has_more: boolean };

export type ForumState = {
  channelId: Id | null;
  info: ForumInfo | null;
  posts: ForumPost[];
  total: number;
  hasMore: boolean;
  loading: boolean;
  failed: boolean;
  filter: ForumFilter;
};

export const forum = writable<ForumState>({
  channelId: null,
  info: null,
  posts: [],
  total: 0,
  hasMore: false,
  loading: false,
  failed: false,
  filter: DEFAULT_FILTER,
});

let epoch = 0;

function base(channelId: Id): string {
  return `/channels/${idSegment(channelId)}/forum`;
}

onDispatch((event, payload) => {
  const state = get(forum);
  if (state.channelId === null || payload.channel_id !== state.channelId) {
    return;
  }
  if (event === "FORUM_UPDATE") {
    forum.update((current) => ({ ...current, info: payload as unknown as ForumInfo }));
  } else if (event === "FORUM_POST_UPDATE" && typeof payload.post === "object" && payload.post !== null) {
    const post = payload.post as ForumPost;
    forum.update((current) => withPost(current, post));
  }
});

function withPost(state: ForumState, post: ForumPost): ForumState {
  const posts = mergePost(state.posts, post, state.filter);
  return { ...state, posts, total: Math.max(0, state.total + posts.length - state.posts.length) };
}

export async function openForum(channelId: Id, filter: ForumFilter = DEFAULT_FILTER): Promise<void> {
  forum.set({
    channelId,
    info: null,
    posts: [],
    total: 0,
    hasMore: false,
    loading: true,
    failed: false,
    filter,
  });
  const info = await run(() => request<ForumInfo>("GET", base(channelId)));
  if (get(forum).channelId === channelId) {
    forum.update((current) => ({ ...current, info: info ?? null }));
  }
  await loadPosts(false);
}

export async function loadPosts(append: boolean): Promise<void> {
  const state = get(forum);
  const channelId = state.channelId;
  if (channelId === null) {
    return;
  }
  epoch += 1;
  const current = epoch;
  const offset = append ? state.posts.length : 0;
  forum.update((value) => ({ ...value, loading: true }));
  const page = await run(() =>
    request<ForumPage>("GET", `${base(channelId)}/posts?${postsQuery(state.filter, offset, FORUM_PAGE)}`),
  );
  if (current !== epoch || get(forum).channelId !== channelId) {
    return;
  }
  forum.update((value) => {
    if (page === undefined) {
      return append
        ? { ...value, loading: false, failed: true }
        : { ...value, posts: [], total: 0, hasMore: false, loading: false, failed: true };
    }
    const listed = page.posts;
    const posts = append ? [...value.posts, ...listed.filter((post) => !value.posts.some((entry) => entry.thread.id === post.thread.id))] : listed;
    return {
      ...value,
      posts: [...posts].sort(comparePosts(value.filter.sort)),
      total: page.total,
      hasMore: page.has_more,
      loading: false,
      failed: false,
    };
  });
}

export function setFilter(patch: Partial<ForumFilter>): void {
  forum.update((state) => ({ ...state, filter: { ...state.filter, ...patch } }));
  void loadPosts(false);
}

export async function createPost(
  channelId: Id,
  title: string,
  content: string,
  tagIds: Id[],
  files: File[],
  spoilers: readonly boolean[] = [],
  sensitives: readonly boolean[] = [],
): Promise<ForumPost | null> {
  const outcome = await attempt(async () => {
    const attachments = await Promise.all(
      files.map(async (file, index) => {
        const stored = await uploadFile({ channelId }, file, () => undefined, null, spoilers[index] === true).done;
        return sensitives[index] === true ? setUploadMarks(stored.id, { sensitive: true }) : stored;
      }),
    );
    return request<ForumPost>("POST", `${base(channelId)}/posts`, {
      title: title.trim(),
      content,
      tag_ids: tagIds,
      attachment_ids: attachments.map((attachment) => attachment.id),
    });
  }, FORUM_REFUSALS);
  if (!outcome.ok) {
    app.update((state) => ({ ...state, error: outcome.error }));
    return null;
  }
  const created = outcome.value;
  forum.update((state) => (state.channelId === channelId ? withPost(state, created) : state));
  return created;
}

export async function updatePost(
  channelId: Id,
  threadId: Id,
  patch: { title?: string; tag_ids?: Id[]; pinned?: boolean; locked?: boolean; archived?: boolean },
): Promise<boolean> {
  const outcome = await run(() =>
    request<ForumPost>("PATCH", `${base(channelId)}/posts/${idSegment(threadId)}`, patch),
  );
  if (outcome !== undefined) {
    forum.update((state) => (state.channelId === channelId ? withPost(state, outcome) : state));
  }
  return outcome !== undefined;
}

export async function saveTag(
  channelId: Id,
  tagId: Id | null,
  draft: { name: string; emoji: string; moderated: boolean },
): Promise<boolean> {
  const body = { name: draft.name.trim(), emoji: draft.emoji.trim() === "" ? null : draft.emoji.trim(), moderated: draft.moderated };
  const outcome = await run(() =>
    tagId === null
      ? request<ForumTag>("POST", `${base(channelId)}/tags`, body)
      : request<ForumTag>("PATCH", `${base(channelId)}/tags/${idSegment(tagId)}`, body),
  );
  return outcome !== undefined;
}

export async function deleteTag(channelId: Id, tagId: Id): Promise<boolean> {
  const outcome = await run(async () => {
    await request<unknown>("DELETE", `${base(channelId)}/tags/${idSegment(tagId)}`);
    return true;
  });
  return outcome === true;
}

export async function setRequireTag(channelId: Id, required: boolean): Promise<boolean> {
  const outcome = await run(() => request<ForumInfo>("PATCH", base(channelId), { require_tag: required }));
  if (outcome !== undefined) {
    forum.update((state) => (state.channelId === channelId ? { ...state, info: outcome } : state));
  }
  return outcome !== undefined;
}

export async function setAutoArchive(channelId: Id, secs: number): Promise<boolean> {
  const outcome = await run(() => request<ForumInfo>("PATCH", base(channelId), { auto_archive_secs: secs }));
  if (outcome !== undefined) {
    forum.update((state) => (state.channelId === channelId ? { ...state, info: outcome } : state));
  }
  return outcome !== undefined;
}
