import { get } from "svelte/store";
import { ApiError } from "./api";
import type { Id } from "./api";
import { uiIntent } from "./contextMenu";
import { displayNow } from "./displayPrefs";
import { FAILURE_ACTION_LABELS, failureNotice } from "./failureNotice";
import type { FailureInput, FailureNotice, FailurePlace } from "./failureNotice";
import { displayName, formatBytes, localeTag } from "./format";
import { app, findUser, uploadLimit } from "./store";
import { pushToast } from "./toasts";

function show(notice: FailureNotice): void {
  const action = notice.action;
  pushToast({
    title: notice.title,
    body: notice.body,
    tone: "info",
    action: action === null
      ? null
      : { label: FAILURE_ACTION_LABELS[action], testid: `failure-action-${action}`, run: () => uiIntent.set({ kind: "account", section: "privacy" }) },
  });
}

function input(failure: unknown, place: FailurePlace, blockedByMe: boolean, peerName: string | null): FailureInput {
  const error = failure instanceof ApiError ? failure : null;
  return {
    status: error?.status ?? (place === "channel" ? 0 : 403),
    code: error?.code ?? null,
    message: error?.message ?? (failure instanceof Error ? failure.message : ""),
    retryAfter: error?.retryAfter ?? null,
    place,
    blockedByMe,
    peerName,
    maxFileLabel: formatBytes(uploadLimit()),
    now: Date.now(),
    locale: localeTag(displayNow().locale),
  };
}

export function explainDmRefusal(userId: Id, failure: unknown): void {
  const state = get(app);
  const blocked = state.relationships.some((entry) => entry.user.id === userId && entry.kind === "blocked");
  show(failureNotice(input(failure, "dm", blocked, displayName(findUser(state, userId), userId))));
}

export function explainFailure(place: FailurePlace, id: Id, failure: unknown): void {
  const state = get(app);
  const channel = place === "channel" ? null : (state.dms.find((entry) => entry.id === id) ?? null);
  const peer = channel === null || channel.is_group ? null : (channel.recipients.find((user) => user.id !== state.user?.id) ?? null);
  const blocked = peer !== null && state.relationships.some((entry) => entry.user.id === peer.id && entry.kind === "blocked");
  const error = failure instanceof ApiError ? failure : null;
  show(failureNotice({ ...input(failure, place, blocked, peer === null ? null : displayName(peer, peer.id)), status: error?.status ?? 0 }));
}
