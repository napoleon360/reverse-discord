import { ApiError, idSegment, postForm, request } from "./apiAll";
import { imageRefusal } from "./imageRefusal";
import type { DmChannel, Id } from "./apiAll";
import { groupModal } from "./panels";
import { app, run, showFriends } from "./store";

function keep(channel: DmChannel | undefined): boolean {
  if (channel === undefined) {
    return false;
  }
  app.update((state) => ({
    ...state,
    dms: state.dms.map((entry) => (entry.id === channel.id ? channel : entry)),
  }));
  return true;
}

function path(dmId: Id): string {
  return `/dms/${idSegment(dmId)}`;
}

export async function renameGroup(dmId: Id, name: string): Promise<boolean> {
  const trimmed = name.trim();
  return keep(
    await run(() =>
      request<DmChannel>("PATCH", path(dmId), { name: trimmed === "" ? null : trimmed }),
    ),
  );
}

const GROUP_ICON_MAX_BYTES = 8 * 1024 * 1024;

export async function uploadGroupIcon(dmId: Id, file: File): Promise<boolean> {
  return keep(
    await run(() =>
      postForm<DmChannel>(`${path(dmId)}/icon`, {}, file).catch((failure: unknown) => {
        const precise =
          failure instanceof ApiError
            ? imageRefusal("group-icon", failure.code, failure.status, GROUP_ICON_MAX_BYTES)
            : null;
        throw precise === null ? failure : new Error(precise);
      }),
    ),
  );
}

export async function removeGroupIcon(dmId: Id): Promise<boolean> {
  return keep(await run(() => request<DmChannel>("DELETE", `${path(dmId)}/icon`)));
}

export async function addGroupRecipient(dmId: Id, userId: Id): Promise<boolean> {
  return keep(
    await run(() => request<DmChannel>("PUT", `${path(dmId)}/recipients/${idSegment(userId)}`)),
  );
}

export async function removeGroupRecipient(dmId: Id, userId: Id): Promise<boolean> {
  const done = await run(async () => {
    await request<void>("DELETE", `${path(dmId)}/recipients/${idSegment(userId)}`);
    return true;
  });
  return done === true;
}

export async function leaveGroup(dmId: Id, silent: boolean): Promise<boolean> {
  const done = await run(async () => {
    await request<void>("DELETE", `${path(dmId)}/recipients/@me${silent ? "?silent=true" : ""}`);
    return true;
  });
  if (done !== true) {
    return false;
  }
  groupModal.set(null);
  showFriends();
  app.update((state) => ({ ...state, dms: state.dms.filter((entry) => entry.id !== dmId) }));
  return true;
}
