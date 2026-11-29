import { onDispatch } from "./panels";

let attached = false;

export function attachVoiceLive(): void {
  if (attached) {
    return;
  }
  attached = true;
  onDispatch((event, payload) => {
    if (event === "VOICE_INVITE_CREATE") {
      void import("./voiceInvites").then((invites) => invites.receiveVoiceInvite(payload));
    } else if (event === "VOICE_STREAM_REQUEST") {
      void import("./streamRequests").then((requests) => requests.receiveStreamRequest(payload));
    } else if (event === "USER_KEYBINDS_UPDATE") {
      void import("./keybindRuntime").then((runtime) => runtime.adoptKeybinds(payload));
    }
  });
  void import("./keybindRuntime").then((runtime) => runtime.startKeybinds());
}
