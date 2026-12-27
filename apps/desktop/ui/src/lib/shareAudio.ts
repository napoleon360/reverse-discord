export type ShareSurface = "any" | "monitor" | "window" | "browser";

export type CaptureAttempt = "advanced" | "minimal";

export type ShareFailureKind = "audio" | "audio_blocked" | "denied" | "source" | "activation" | "other" | "clips";

export type ShareAudioIssue = "no_track" | "refused" | "busy" | "unsupported" | "timeout" | "inseparable" | "failed" | "playback";

export const PROCESSING_OFF: Readonly<Record<string, boolean>> = {
  echoCancellation: false,
  noiseSuppression: false,
  autoGainControl: false,
};

const WITHOUT_THE_CALL: Readonly<Record<string, boolean>> = { restrictOwnAudio: true };

type SharedStream = Pick<MediaStream, "getAudioTracks" | "getVideoTracks" | "removeTrack">;

const silenced = new WeakSet<SharedStream>();

export const SHARE_ERROR_NAME = "ScreenShareError";

const RETRYABLE = new Set(["OverconstrainedError", "TypeError"]);

const CANCELLED = new Set(["NotAllowedError", "AbortError"]);

const LOGGED_MESSAGE_MAX = 200;

const AUDIO_ISSUES: readonly ShareAudioIssue[] = ["no_track", "refused", "busy", "unsupported", "timeout", "inseparable", "failed", "playback"];

const FAILURES: Readonly<Record<ShareFailureKind, string>> = {
  audio:
    "Le navigateur a refusé la capture du son de cette source. Essayez une autre source (une fenêtre, un onglet ou l'écran entier), ou passez en direct sans le son.",
  audio_blocked:
    "Windows a bloqué le son de cette source : la capture audio n'a pas pu démarrer. Réessayez avec une fenêtre ou un onglet, ou passez en direct sans le son.",
  denied: "Partage annulé ou refusé par le navigateur.",
  source: "Le navigateur ou le système n'a pas pu capturer cette source : choisissez-en une autre.",
  activation: "Le navigateur demande un nouveau clic pour ouvrir le sélecteur de partage.",
  clips:
    "Le serveur n'a pas confirmé la fin de votre accord pour les clips, et ce partage peut montrer d'autres personnes : il n'a pas démarré. Réessayez dans un instant.",
  other: "Le partage d'écran n'a pas pu démarrer.",
};

const ISSUES: Readonly<Record<ShareAudioIssue, string>> = {
  no_track:
    "Aucune piste audio reçue — activez le partage audio dans le sélecteur, ou partagez l'écran entier ou un onglet.",
  refused:
    "Windows a refusé la capture du son de cette application (elle tourne peut-être en administrateur). Le direct continue sans le son.",
  busy: "La sortie audio est réservée en mode exclusif par une autre application : le son ne peut pas être capturé. Le direct continue sans le son.",
  unsupported:
    "Cette version de Windows ne sépare pas le son d'une application de celui des autres : il faut Windows 10 version 2004 ou plus récent. Le direct continue sans le son.",
  timeout: "Windows n'a pas ouvert la capture du son à temps. Le direct continue sans le son.",
  inseparable:
    "rcord n'a pas pu séparer le son de l'appel de celui de cette source : les personnes qui regardent entendraient les voix de l'appel. Le direct continue sans le son.",
  failed: "Le son de cette source n'a pas pu être capturé. Le direct continue sans le son.",
  playback: "Le son capturé n'a pas pu être préparé pour l'envoi. Le direct continue sans le son.",
};

export const WINDOWS_AUDIO_TIPS: readonly string[] = [
  "Réglez la sortie audio en stéréo, 48 000 Hz (Paramètres de Windows → Son → votre sortie → Format).",
  "Désactivez le mode exclusif et le son spatial de cette sortie.",
  "Avec un casque Bluetooth, choisissez sa sortie « Stéréo » : quand son micro sert, Windows le passe en mode mains libres et la capture échoue.",
];

export const MINIMAL_RETRY_TEXT =
  "Nouvel essai avec des réglages audio minimaux : choisissez de nouveau la source à partager.";

export class ScreenShareError extends Error {
  readonly kind: ShareFailureKind;

  constructor(kind: ShareFailureKind) {
    super(FAILURES[kind]);
    this.name = SHARE_ERROR_NAME;
    this.kind = kind;
  }
}

export function displayMediaOptions(
  video: Record<string, unknown>,
  withAudio: boolean,
  attempt: CaptureAttempt,
  surface: ShareSurface,
  separates: boolean,
): Record<string, unknown> {
  const shaped = surface === "any" ? { ...video } : { ...video, displaySurface: surface };
  const audio = withAudio ? { ...WITHOUT_THE_CALL } : false;
  if (attempt === "minimal") {
    return { video: shaped, audio, selfBrowserSurface: "exclude" };
  }
  return {
    video: shaped,
    audio,
    systemAudio: withAudio && separates ? "include" : "exclude",
    windowAudio: withAudio && separates ? "window" : "exclude",
    selfBrowserSurface: "exclude",
    surfaceSwitching: "include",
    monitorTypeSurfaces: "include",
  };
}

export function separatesTheCall(devices: { getSupportedConstraints?: () => object }): boolean {
  const supported = devices.getSupportedConstraints?.() as { restrictOwnAudio?: unknown } | undefined;
  return supported?.restrictOwnAudio === true;
}

function surfaceOf(stream: SharedStream): unknown {
  return stream.getVideoTracks()[0]?.getSettings().displaySurface;
}

export function keepSoundApart(stream: SharedStream): boolean {
  if (surfaceOf(stream) === "browser") {
    return false;
  }
  let cut = false;
  for (const track of [...stream.getAudioTracks()]) {
    if ((track.getSettings() as { restrictOwnAudio?: unknown }).restrictOwnAudio !== true) {
      stream.removeTrack(track);
      track.stop();
      silenced.add(stream);
      cut = true;
    }
  }
  return cut;
}

export function captureIssue(requested: boolean, stream: SharedStream, separates: boolean): ShareAudioIssue | null {
  if (!missingAudio(requested, stream)) {
    return null;
  }
  return silenced.has(stream) || (!separates && surfaceOf(stream) !== "browser") ? "inseparable" : "no_track";
}

export function failureName(failure: unknown): string {
  if (typeof failure === "object" && failure !== null && typeof (failure as { name?: unknown }).name === "string") {
    return (failure as { name: string }).name;
  }
  return "";
}

export function shouldRetryMinimal(name: string, withAudio: boolean, attempt: CaptureAttempt): boolean {
  return attempt === "advanced" && withAudio && RETRYABLE.has(name);
}

export function classifyShareFailure(name: string, withAudio: boolean): ShareFailureKind {
  if (name === "NotAllowedError") {
    return "denied";
  }
  if (name === "InvalidStateError") {
    return withAudio ? "audio" : "activation";
  }
  if (name === "NotReadableError") {
    return withAudio ? "audio_blocked" : "source";
  }
  if (name === "OverconstrainedError" || name === "AbortError" || name === "TypeError") {
    return withAudio ? "audio" : "source";
  }
  if (name === "NotFoundError") {
    return "source";
  }
  return "other";
}

export function retriedFailureKind(first: string, second: string, withAudio: boolean): ShareFailureKind {
  const original = classifyShareFailure(first, withAudio);
  if (CANCELLED.has(second) || original === "audio_blocked") {
    return original;
  }
  return classifyShareFailure(second, withAudio);
}

export function isAudioFailure(kind: string | null): boolean {
  return kind === "audio" || kind === "audio_blocked";
}

export function failureLine(stage: string, failure: unknown): string {
  const name = failureName(failure) || "Error";
  const raw =
    typeof failure === "object" && failure !== null && typeof (failure as { message?: unknown }).message === "string"
      ? (failure as { message: string }).message
      : "";
  const message = raw.replace(/\s+/g, " ").trim().slice(0, LOGGED_MESSAGE_MAX);
  return `Partage d'écran (${stage}) : ${name}${message === "" ? "" : ` — ${message}`}`;
}

export function shareFailureText(kind: ShareFailureKind): string {
  return FAILURES[kind];
}

export function isShareError(failure: unknown): failure is ScreenShareError {
  return failure instanceof Error && failure.name === SHARE_ERROR_NAME;
}

export function missingAudio(requested: boolean, stream: { getAudioTracks(): readonly unknown[] }): boolean {
  return requested && stream.getAudioTracks().length === 0;
}

export function parseAudioIssue(value: unknown): ShareAudioIssue | null {
  return AUDIO_ISSUES.find((issue) => issue === value) ?? null;
}

export function audioIssueText(issue: ShareAudioIssue): string {
  return ISSUES[issue];
}

export function playbackBlocked(failure: unknown): boolean {
  return failureName(failure) === "NotAllowedError";
}
