import { get } from "svelte/store";
import { initSync, VoiceMls } from "./mls/rcord_mls_wasm.js";
import { onDispatch } from "./panels";
import { app, gateway } from "./store";
import type { AppState } from "./store";
import { MLS_NOTICES, MlsDriver } from "./voiceMlsDriver";
import type { MlsLink } from "./voiceMlsDriver";
import { mlsView } from "./voiceMlsStatus";

let loading: Promise<boolean> | null = null;
let driver: MlsDriver | null = null;
let wired = false;

function supported(): boolean {
  return typeof WebAssembly === "object" && typeof WebAssembly.compile === "function";
}

async function compile(): Promise<boolean> {
  if (!supported()) {
    return false;
  }
  const response = await fetch(new URL("./mls/rcord_mls_wasm_bg.wasm", import.meta.url));
  if (!response.ok) {
    return false;
  }
  initSync({ module: await WebAssembly.compile(await response.arrayBuffer()) });
  return true;
}

function loadModule(): Promise<boolean> {
  loading ??= compile().then(
    (ready) => {
      if (!ready) {
        loading = null;
      }
      return ready;
    },
    () => {
      loading = null;
      return false;
    },
  );
  return loading;
}

function roster(state: AppState, channelId: string): string[] {
  return Object.entries(state.voiceStates)
    .filter(([, presence]) => presence.channelId === channelId && presence.bot !== true)
    .map(([userId]) => userId);
}

const link: MlsLink = {
  open: (userId) => VoiceMls.open(userId),
  send: (op, data) => gateway?.sendOp(op, data) === true,
  roster: (channelId) => roster(get(app), channelId),
  publish: (view) => mlsView.set(view),
  now: () => Date.now(),
  later: (run, ms) => setTimeout(run, ms),
  cancel: (handle) => clearTimeout(handle),
};

export function stopMls(): void {
  driver?.stop();
  driver = null;
}

function follow(state: AppState): void {
  if (driver !== null && (!state.voice.connected || state.voice.channelId !== driver.channelId)) {
    stopMls();
  }
}

function wire(): void {
  if (wired) {
    return;
  }
  wired = true;
  onDispatch((event, payload) => {
    if (event.startsWith("VOICE_MLS_")) {
      driver?.receive(event, payload);
    }
  });
  app.subscribe(follow);
}

export function startMls(): void {
  wire();
  const state = get(app);
  const channelId = state.voice.channelId;
  const userId = state.user?.id;
  stopMls();
  if (!state.voice.connected || channelId === null || userId === undefined) {
    return;
  }
  const current = new MlsDriver(link, channelId, userId);
  driver = current;
  mlsView.set(current.view());
  void loadModule().then((ready) => {
    if (driver !== current || !current.active) {
      return;
    }
    if (ready) {
      current.start();
    } else {
      current.fail(MLS_NOTICES.module);
    }
  });
}
