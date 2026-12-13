import { get } from "svelte/store";
import type { Id } from "./api";
import { displayName } from "./format";
import { deliverAlert } from "./notify";
import { findSetting, isMuted } from "./notifyRule";
import { openDirectMessage } from "./sharedActions";
import { streamerQuiet } from "./streamerMode";
import { app, findUser, playFx, showFriends } from "./store";
import { alertText } from "./socialText";
import { pushToast } from "./toasts";

export const GROUP_WINDOW_MS = 3_000;

let gathered: Id[] = [];
let timer: ReturnType<typeof setTimeout> | null = null;

function allowed(): boolean {
  const state = get(app);
  if (state.user === null || state.settings.ui.friend_online_alerts === false || state.selfStatus === "dnd") {
    return false;
  }
  const global = findSetting(state.settings, "global", null);
  return !isMuted(global, Math.floor(Date.now() / 1000)) && global?.level !== "nothing";
}

function flush(): void {
  timer = null;
  const state = get(app);
  const friends = gathered.filter((userId) => state.onlineAlerts.includes(userId));
  gathered = [];
  if (friends.length === 0 || !allowed()) {
    return;
  }
  const names = friends.map((userId) => displayName(findUser(state, userId), userId));
  const text = alertText(names);
  const single = friends.length === 1 ? friends[0] : null;
  const activate = (): void => {
    if (single !== null) {
      void openDirectMessage(single);
    } else {
      showFriends();
    }
  };
  deliverAlert("normal", state.notifications, playFx, {
    title: text.title,
    body: text.body,
    tag: single === null ? "rcord-friends-online" : `rcord-friend-online-${single}`,
    onActivate: activate,
  });
  if (streamerQuiet("notifications")) {
    return;
  }
  pushToast({
    title: text.title,
    body: text.body,
    tone: "info",
    action:
      single === null
        ? { label: "Voir les amis en ligne", testid: "friend-online-open", run: activate }
        : { label: "Envoyer un message", testid: "friend-online-open", run: activate },
  });
}

export function friendCameOnline(userId: Id): void {
  if (!gathered.includes(userId)) {
    gathered.push(userId);
  }
  if (timer === null) {
    timer = setTimeout(flush, GROUP_WINDOW_MS);
  }
}
