import type { EncoderKind, VideoCodecName } from "./videoCodecs";

export type ShareProfile = "720p30" | "1080p30" | "720p60" | "1080p60" | "1440p30" | "1440p60" | "2160p30" | "2160p60";

export type LayerPlan = { scale: number; maxBitrate: number; fps: number; active: boolean };

export type ProfilePlan = { width: number; height: number; fps: number; layers: LayerPlan[] };

export const PROFILES: Record<ShareProfile, ProfilePlan> = {
  "720p30": {
    width: 1280,
    height: 720,
    fps: 30,
    layers: [
      { scale: 2, maxBitrate: 300_000, fps: 30, active: true },
      { scale: 1, maxBitrate: 2_500_000, fps: 30, active: true },
      { scale: 1, maxBitrate: 2_500_000, fps: 30, active: false },
    ],
  },
  "1080p30": {
    width: 1920,
    height: 1080,
    fps: 30,
    layers: [
      { scale: 3, maxBitrate: 300_000, fps: 30, active: true },
      { scale: 1.5, maxBitrate: 2_500_000, fps: 30, active: true },
      { scale: 1, maxBitrate: 6_000_000, fps: 30, active: true },
    ],
  },
  "720p60": {
    width: 1280,
    height: 720,
    fps: 60,
    layers: [
      { scale: 2, maxBitrate: 500_000, fps: 30, active: true },
      { scale: 1, maxBitrate: 4_000_000, fps: 60, active: true },
      { scale: 1, maxBitrate: 4_000_000, fps: 60, active: false },
    ],
  },
  "1080p60": {
    width: 1920,
    height: 1080,
    fps: 60,
    layers: [
      { scale: 3, maxBitrate: 500_000, fps: 30, active: true },
      { scale: 1.5, maxBitrate: 3_000_000, fps: 60, active: true },
      { scale: 1, maxBitrate: 8_000_000, fps: 60, active: true },
    ],
  },
  "1440p60": {
    width: 2560,
    height: 1440,
    fps: 60,
    layers: [
      { scale: 4, maxBitrate: 500_000, fps: 30, active: true },
      { scale: 2, maxBitrate: 3_000_000, fps: 60, active: true },
      { scale: 1, maxBitrate: 12_000_000, fps: 60, active: true },
    ],
  },
  "1440p30": {
    width: 2560,
    height: 1440,
    fps: 30,
    layers: [
      { scale: 4, maxBitrate: 400_000, fps: 30, active: true },
      { scale: 2, maxBitrate: 2_500_000, fps: 30, active: true },
      { scale: 1, maxBitrate: 8_000_000, fps: 30, active: true },
    ],
  },
  "2160p30": {
    width: 3840,
    height: 2160,
    fps: 30,
    layers: [
      { scale: 6, maxBitrate: 600_000, fps: 30, active: true },
      { scale: 3, maxBitrate: 3_000_000, fps: 30, active: true },
      { scale: 1, maxBitrate: 14_000_000, fps: 30, active: true },
    ],
  },
  "2160p60": {
    width: 3840,
    height: 2160,
    fps: 60,
    layers: [
      { scale: 6, maxBitrate: 800_000, fps: 30, active: true },
      { scale: 3, maxBitrate: 4_500_000, fps: 60, active: true },
      { scale: 1, maxBitrate: 20_000_000, fps: 60, active: true },
    ],
  },
};


export type PresetLimits = {
  sourceWidth: number | null;
  sourceHeight: number | null;
  smooth: Partial<Record<ShareProfile, boolean>>;
  uplinkKbps: number | null;
};

export type PresetVerdict = { allowed: true; reason: null } | { allowed: false; reason: string };

type EncodingProbe = (config: {
  type: "webrtc";
  video: { contentType: string; width: number; height: number; bitrate: number; framerate: number };
}) => Promise<{ supported: boolean; smooth: boolean; powerEfficient: boolean }>;

export const UPLINK_MARGIN = 0.85;

const ALWAYS: ShareProfile = "720p30";

const LIGHTER: Record<ShareProfile, ShareProfile | null> = {
  "720p30": null,
  "720p60": "720p30",
  "1080p30": "720p30",
  "1080p60": "720p60",
  "1440p30": "1080p30",
  "1440p60": "1080p60",
  "2160p30": "1440p30",
  "2160p60": "1440p60",
};

export function uploadKbps(profile: ShareProfile): number {
  return Math.round(
    PROFILES[profile].layers.filter((layer) => layer.active).reduce((sum, layer) => sum + layer.maxBitrate, 0) / 1000,
  );
}

export function lighterProfile(profile: ShareProfile): ShareProfile | null {
  return LIGHTER[profile];
}

function megabits(kbps: number): string {
  return (kbps / 1000).toLocaleString("fr-FR", { maximumFractionDigits: 1 });
}

export function presetVerdict(profile: ShareProfile, limits: PresetLimits): PresetVerdict {
  if (profile === ALWAYS) {
    return { allowed: true, reason: null };
  }
  const plan = PROFILES[profile];
  const { sourceWidth, sourceHeight } = limits;
  if (sourceWidth !== null && sourceHeight !== null && sourceWidth > 0 && sourceHeight > 0) {
    const longest = Math.max(sourceWidth, sourceHeight);
    const shortest = Math.min(sourceWidth, sourceHeight);
    if (plan.width > longest && plan.height > shortest) {
      return {
        allowed: false,
        reason: `La source ne fait que ${sourceWidth}×${sourceHeight} : ${plan.height}p n'apporterait rien.`,
      };
    }
  }
  if (limits.smooth[profile] === false) {
    return {
      allowed: false,
      reason: `Votre encodeur vidéo ne tient pas ${plan.height}p à ${plan.fps} images par seconde.`,
    };
  }
  const needed = uploadKbps(profile);
  if (limits.uplinkKbps !== null && needed > limits.uplinkKbps * UPLINK_MARGIN) {
    return {
      allowed: false,
      reason: `Votre débit montant mesuré (${megabits(limits.uplinkKbps)} Mbit/s) ne suffit pas : il en faut ${megabits(needed)}.`,
    };
  }
  return { allowed: true, reason: null };
}

function encodingProbe(): EncodingProbe | null {
  const capabilities = (typeof navigator === "undefined" ? undefined : navigator.mediaCapabilities) as
    | { encodingInfo?: EncodingProbe }
    | undefined;
  return typeof capabilities?.encodingInfo === "function" ? capabilities.encodingInfo.bind(capabilities) : null;
}

export async function probeEncoders(
  profiles: readonly ShareProfile[],
  codecs: readonly VideoCodecName[],
  probe: EncodingProbe | null = encodingProbe(),
): Promise<Partial<Record<ShareProfile, boolean>>> {
  if (probe === null) {
    return {};
  }
  const verdicts: Partial<Record<ShareProfile, boolean>> = {};
  for (const profile of profiles) {
    const plan = PROFILES[profile];
    const top = plan.layers.filter((layer) => layer.active).reduce((best, layer) => Math.max(best, layer.maxBitrate), 0);
    let smooth = false;
    let answered = false;
    for (const codec of codecs) {
      try {
        const info = await probe({
          type: "webrtc",
          video: {
            contentType: `video/${codec}`,
            width: plan.width,
            height: plan.height,
            bitrate: top,
            framerate: plan.fps,
          },
        });
        answered = true;
        if (info.supported && info.smooth) {
          smooth = true;
          break;
        }
      } catch {
        continue;
      }
    }
    if (answered) {
      verdicts[profile] = smooth;
    }
  }
  return verdicts;
}

export type AdviceKind = "audience" | "encoder";

export type BroadcastAdvice = { kind: AdviceKind; text: string; lighter: ShareProfile | null };

export type BroadcastSample = {
  profile: ShareProfile;
  audience: readonly number[] | null;
  limitation: string | null;
  encoder: EncoderKind | null;
};

export const ADVICE_AFTER = 3;

export const LAYER_LABELS: Record<string, string> = { low: "Basse", mid: "Moyenne", high: "Haute" };

export function profileLabel(profile: ShareProfile): string {
  const plan = PROFILES[profile];
  return `${plan.height === 2160 ? "4K" : `${plan.height}p`} · ${plan.fps} i/s`;
}

export function highLayerActive(profile: ShareProfile): boolean {
  return PROFILES[profile].layers[2]?.active === true;
}

function viewers(audience: readonly number[] | null): number {
  return (audience ?? []).reduce((sum, count) => sum + count, 0);
}

export class AdviceTracker {
  private starved = 0;
  private strained = 0;

  observe(sample: BroadcastSample): BroadcastAdvice | null {
    const watching = viewers(sample.audience);
    const nobodyHigh = watching > 0 && (sample.audience?.[2] ?? 0) === 0 && highLayerActive(sample.profile);
    this.starved = nobodyHigh ? this.starved + 1 : 0;
    this.strained = sample.limitation === "cpu" ? this.strained + 1 : 0;
    const lighter = lighterProfile(sample.profile);
    if (this.strained >= ADVICE_AFTER) {
      const software = sample.encoder === "gpu" ? "" : " (encodage logiciel)";
      return {
        kind: "encoder",
        text: `Votre processeur peine à encoder ${profileLabel(sample.profile)}${software} : l'image perd en netteté ou en fluidité.`,
        lighter,
      };
    }
    if (this.starved >= ADVICE_AFTER) {
      const text =
        watching === 1
          ? "Votre spectateur ne reçoit pas la qualité haute (connexion trop juste ou qualité réduite à sa demande) : vous l'envoyez pour rien."
          : `Aucun de vos ${watching} spectateurs ne reçoit la qualité haute (connexion trop juste ou qualité réduite à leur demande) : vous l'envoyez pour rien.`;
      return {
        kind: "audience",
        text,
        lighter,
      };
    }
    return null;
  }

  reset(): void {
    this.starved = 0;
    this.strained = 0;
  }
}

export function instanceCapped(bitrate: number, layerCapKbps: number | null): number {
  return layerCapKbps === null || layerCapKbps <= 0 ? bitrate : Math.min(bitrate, layerCapKbps * 1000);
}

export function recordUplink(current: number | null, availableKbps: number | null, bandwidthLimited: boolean): number | null {
  if (availableKbps === null || availableKbps <= 0) {
    return current;
  }
  if (bandwidthLimited) {
    return Math.max(current ?? 0, availableKbps);
  }
  return current !== null && availableKbps > current ? availableKbps : current;
}
