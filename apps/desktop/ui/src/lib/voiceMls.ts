import { get } from "svelte/store";
import type { MediaCipher } from "./mediaCipher";
import { initSync, VoiceMls } from "./mls/rcord_mls_wasm.js";
import { onDispatch } from "./panels";
import { app, gateway } from "./store";
import type { AppState } from "./store";
import { CRASH_RETRIES, MLS_NOTICES, MlsDriver, OP_WITHDRAW, PackageReserve, RETRY_MS } from "./voiceMlsDriver";
import type { MlsLink, MlsPhase } from "./voiceMlsDriver";
import { mlsView } from "./voiceMlsStatus";

const AGREEMENT_LIMIT_MS = 20_000;

let loading: Promise<boolean> | null = null;
let driver: MlsDriver | null = null;
let cipher: MediaCipher | null = null;
let followed: { voiceStates: AppState["voiceStates"]; status: AppState["gatewayStatus"] } | null = null;
let wired = false;
let awaited: ReturnType<typeof setTimeout> | null = null;
const reserve = new PackageReserve();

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
  publish: (view) => {
    mlsView.set(view);
    supervise(view.phase);
  },
  agreed: (engine) => {
    const senders = cipher === null ? undefined : engine.senders();
    if (senders !== undefined) {
      cipher?.agreed(senders);
      senders.free();
    }
  },
  lost: () => cipher?.lost(),
  reserve,
  now: () => Date.now(),
  later: (run, ms) => setTimeout(run, ms),
  cancel: (handle) => clearTimeout(handle),
};

function supervise(phase: MlsPhase): void {
  if (awaited !== null && phase !== "waiting" && phase !== "founding" && phase !== "committing") {
    clearTimeout(awaited);
    awaited = null;
  } else if (awaited === null && (phase === "waiting" || phase === "founding" || phase === "committing")) {
    awaited = setTimeout(() => {
      awaited = null;
      driver?.restart();
    }, AGREEMENT_LIMIT_MS);
  }
}

export function stopMls(): void {
  driver?.stop();
  driver = null;
  cipher = null;
  followed = null;
}

function follow(state: AppState): void {
  if (driver !== null && (!state.voice.connected || state.voice.channelId !== driver.channelId)) {
    stopMls();
  }
  if (
    driver !== null &&
    cipher !== null &&
    (followed?.voiceStates !== state.voiceStates || followed.status !== state.gatewayStatus)
  ) {
    followed = { voiceStates: state.voiceStates, status: state.gatewayStatus };
    cipher.follow(roster(state, driver.channelId), state.gatewayStatus === "online");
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

export function startMls(sealed: MediaCipher | null): void {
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
  cipher = sealed;
  mlsView.set(current.view());
  follow(state);
  begin(current, 0);
}

function begin(current: MlsDriver, attempt: number): void {
  void loadModule().then((ready) => {
    if (driver !== current || !current.active) {
      return;
    }
    if (ready) {
      current.start();
      return;
    }
    const again = attempt < CRASH_RETRIES;
    current.fail(MLS_NOTICES.module, again);
    link.send(OP_WITHDRAW, {});
    if (again) {
      setTimeout(() => {
        if (driver === current && current.active) {
          begin(current, attempt + 1);
        }
      }, RETRY_MS);
    }
  });
}
