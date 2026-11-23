export type PushToTalkCue = "ptt_on" | "ptt_off";

export type PushToTalkSource = {
  enabled: () => boolean;
  key: () => string;
  releaseMs: () => number;
  onChange: (held: boolean) => void;
  sound?: (cue: PushToTalkCue) => void;
};

export type PushToTalk = {
  release: () => void;
  uninstall: () => void;
  press: () => void;
  lift: () => void;
};

type HoldOrigin = "window" | "global";

const NAMED_KEYS: Readonly<Record<string, string>> = {
  Backquote: "²",
  Space: "Espace",
  Tab: "Tab",
  Enter: "Entrée",
  Backspace: "Retour arrière",
  CapsLock: "Verr. maj.",
  ControlLeft: "Ctrl gauche",
  ControlRight: "Ctrl droit",
  ShiftLeft: "Maj gauche",
  ShiftRight: "Maj droite",
  AltLeft: "Alt",
  AltRight: "Alt Gr",
  MetaLeft: "Windows gauche",
  MetaRight: "Windows droite",
  ContextMenu: "Menu",
  Insert: "Inser",
  Delete: "Suppr",
  Home: "Origine",
  End: "Fin",
  PageUp: "Page précédente",
  PageDown: "Page suivante",
  ArrowUp: "Flèche haut",
  ArrowDown: "Flèche bas",
  ArrowLeft: "Flèche gauche",
  ArrowRight: "Flèche droite",
  Pause: "Pause",
  ScrollLock: "Arrêt défil.",
  PrintScreen: "Impr. écran",
  NumLock: "Verr. num.",
  Minus: "Moins",
  Equal: "Égal",
  BracketLeft: "Crochet gauche",
  BracketRight: "Crochet droit",
  Backslash: "Barre oblique inverse",
  Semicolon: "Point-virgule",
  Quote: "Apostrophe",
  Comma: "Virgule",
  Period: "Point",
  Slash: "Barre oblique",
  IntlBackslash: "Chevrons",
};

let suspended = false;

export function keyLabel(code: string): string {
  const named = NAMED_KEYS[code];
  if (named !== undefined) {
    return named;
  }
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) {
    return letter[1];
  }
  const digit = /^Digit(\d)$/.exec(code);
  if (digit) {
    return digit[1];
  }
  const numpad = /^Numpad(.+)$/.exec(code);
  if (numpad) {
    return `Pavé numérique ${numpad[1]}`;
  }
  return code;
}

export function suspendPushToTalk(value: boolean): void {
  suspended = value;
}

function editable(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  if (target.isContentEditable) {
    return true;
  }
  if (target instanceof HTMLTextAreaElement || target.getAttribute("role") === "combobox") {
    return true;
  }
  if (target instanceof HTMLInputElement) {
    return !["checkbox", "radio", "button", "submit", "reset", "range", "color", "file"].includes(
      target.type,
    );
  }
  return false;
}

export function installPushToTalk(source: PushToTalkSource): PushToTalk {
  let held = false;
  let origin: HoldOrigin | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const clearTimer = (): void => {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
  };

  const release = (audible = true): void => {
    clearTimer();
    origin = null;
    if (held) {
      held = false;
      source.onChange(false);
      if (audible) {
        source.sound?.("ptt_off");
      }
    }
  };

  const hold = (from: HoldOrigin): void => {
    clearTimer();
    if (held) {
      return;
    }
    held = true;
    origin = from;
    source.onChange(true);
    source.sound?.("ptt_on");
  };

  const scheduleRelease = (): void => {
    if (!held) {
      return;
    }
    clearTimer();
    const delay = Math.max(0, source.releaseMs());
    if (delay === 0) {
      release();
      return;
    }
    timer = setTimeout(() => {
      timer = null;
      release();
    }, delay);
  };

  const releaseWindowHold = (): void => {
    if (origin !== "global") {
      release();
    }
  };

  const matches = (event: KeyboardEvent): boolean =>
    !suspended && source.enabled() && event.code !== "" && event.code === source.key();

  const onKeyDown = (event: KeyboardEvent): void => {
    if (!matches(event)) {
      return;
    }
    if (!held && editable(event.target) && event.key.length === 1) {
      return;
    }
    clearTimer();
    if (event.repeat || held) {
      return;
    }
    hold("window");
  };

  const onKeyUp = (event: KeyboardEvent): void => {
    if (held && event.code === source.key()) {
      scheduleRelease();
    }
  };

  const onVisibility = (): void => {
    if (document.visibilityState !== "visible") {
      releaseWindowHold();
    }
  };

  window.addEventListener("keydown", onKeyDown, true);
  window.addEventListener("keyup", onKeyUp, true);
  window.addEventListener("blur", releaseWindowHold);
  document.addEventListener("visibilitychange", onVisibility);

  return {
    release: () => release(),
    press: () => {
      if (!suspended && source.enabled()) {
        hold("global");
      }
    },
    lift: scheduleRelease,
    uninstall: () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
      window.removeEventListener("blur", releaseWindowHold);
      document.removeEventListener("visibilitychange", onVisibility);
      release(false);
    },
  };
}
