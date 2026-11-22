export const MEMBER_LIST_KEY = "rcord.memberList";

const HIDDEN = "hidden";
const SHOWN = "shown";

type Reader = Pick<Storage, "getItem">;

type Writer = Pick<Storage, "setItem">;

export function readMemberListHidden(storage: Reader | null): boolean {
  try {
    return storage?.getItem(MEMBER_LIST_KEY) === HIDDEN;
  } catch {
    return false;
  }
}

export function storeMemberListHidden(storage: Writer | null, hidden: boolean): void {
  try {
    storage?.setItem(MEMBER_LIST_KEY, hidden ? HIDDEN : SHOWN);
  } catch {
    return;
  }
}
