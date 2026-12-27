import { getBaseUrl } from "./api";
import { openChatOverlay } from "./chatOverlay";
import { inviteCodeOf } from "./invites";
import { openInviteLanding } from "./store";

type InviteCover = { mark?: "invite"; href?: string; follow?: (event: MouseEvent) => void };

export function leadsToInvite(url: string): boolean {
  return inviteCodeOf(url, null) !== null;
}

export function inviteCover(url: string, label: string, hidden: boolean): InviteCover {
  if (!leadsToInvite(url)) {
    return {};
  }
  if (!hidden) {
    return { mark: "invite" };
  }
  const follow = (event: MouseEvent): void => {
    if (event.button > 1) {
      return;
    }
    event.preventDefault();
    const code = inviteCodeOf(url, getBaseUrl());
    if (code === null) {
      openChatOverlay({ kind: "link", url, label });
    } else {
      openInviteLanding(code);
    }
  };
  return { mark: "invite", href: "#invitation", follow };
}
