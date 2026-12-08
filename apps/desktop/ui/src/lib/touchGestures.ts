import { get } from "svelte/store";
import {
  drawerIntent,
  fromLeftEdge,
  messageIdOf,
  replyOffset,
  replyProgress,
  replyTriggered,
  settleAxis,
} from "./mobileGestures";
import type { Point, SwipeAxis } from "./mobileGestures";
import { app, setReplyTarget } from "./store";
import { setDmReplyTarget } from "./sharedActions";

export type DrawerControls = {
  drawerOpen: () => boolean;
  open: () => void;
  close: () => void;
};

type Gesture = {
  start: Point;
  axis: SwipeAxis;
  message: HTMLElement | null;
  edge: boolean;
  dx: number;
};

let attached = false;

function pointOf(event: TouchEvent): Point | null {
  const touch = event.touches[0] ?? event.changedTouches[0];
  return touch === undefined ? null : { x: touch.clientX, y: touch.clientY };
}

function messageUnder(target: EventTarget | null): HTMLElement | null {
  if (!(target instanceof Element)) {
    return null;
  }
  if (target.closest("button, a, input, textarea, select, [contenteditable='true'], video, audio") !== null) {
    return null;
  }
  const article = target.closest<HTMLElement>("article.message");
  return article !== null && messageIdOf(article.id) !== null ? article : null;
}

function paint(element: HTMLElement, offset: number, progress: number): void {
  element.style.transform = offset === 0 ? "" : `translateX(${offset}px)`;
  element.style.setProperty("--swipe-reply", String(progress));
  element.classList.toggle("swiping-reply", offset > 0);
  element.classList.toggle("swipe-armed", progress >= 1);
}

function release(element: HTMLElement): void {
  element.style.transition = "transform 160ms ease-out";
  paint(element, 0, 0);
  window.setTimeout(() => {
    element.style.transition = "";
  }, 180);
}

function reply(element: HTMLElement): void {
  const messageId = messageIdOf(element.id);
  if (messageId === null) {
    return;
  }
  const state = get(app);
  const channelMessage = state.messages.find((entry) => entry.id === messageId);
  if (channelMessage !== undefined) {
    setReplyTarget(channelMessage);
  } else {
    const direct = state.dmMessages.find((entry) => entry.id === messageId);
    if (direct === undefined) {
      return;
    }
    setDmReplyTarget(direct);
  }
  navigator.vibrate?.(12);
  window.setTimeout(() => {
    document.querySelector<HTMLElement>("[data-testid='message-input'], textarea")?.focus();
  }, 0);
}

export function attachGestures(drawer: DrawerControls): void {
  if (attached) {
    return;
  }
  attached = true;
  let gesture: Gesture | null = null;
  window.addEventListener(
    "touchstart",
    (event) => {
      const start = pointOf(event);
      if (start === null || event.touches.length > 1) {
        gesture = null;
        return;
      }
      gesture = {
        start,
        axis: "pending",
        message: messageUnder(event.target),
        edge: fromLeftEdge(start) && !drawer.drawerOpen(),
        dx: 0,
      };
    },
    { passive: true },
  );
  window.addEventListener(
    "touchmove",
    (event) => {
      const current = pointOf(event);
      if (gesture === null || current === null) {
        return;
      }
      gesture.axis = settleAxis(gesture.axis, gesture.start, current);
      gesture.dx = current.x - gesture.start.x;
      if (gesture.axis === "horizontal" && gesture.message !== null && !gesture.edge) {
        paint(gesture.message, replyOffset(gesture.axis, gesture.dx), replyProgress(gesture.axis, gesture.dx));
      }
    },
    { passive: true },
  );
  const finish = (event: TouchEvent): void => {
    const end = pointOf(event);
    const done = gesture;
    gesture = null;
    if (done === null || end === null) {
      return;
    }
    const intent = drawerIntent(drawer.drawerOpen(), done.start, end, done.axis);
    if (done.message !== null) {
      release(done.message);
    }
    if (intent === "open" && done.edge) {
      drawer.open();
      return;
    }
    if (intent === "close") {
      drawer.close();
      return;
    }
    if (done.message !== null && !done.edge && replyTriggered(done.axis, done.dx)) {
      reply(done.message);
    }
  };
  window.addEventListener("touchend", finish, { passive: true });
  window.addEventListener(
    "touchcancel",
    () => {
      if (gesture?.message) {
        release(gesture.message);
      }
      gesture = null;
    },
    { passive: true },
  );
}
