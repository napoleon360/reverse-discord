import { get } from "svelte/store";
import type { Id } from "./api";
import { saveBlob } from "./download";
import { app } from "./store";
import { voiceStatsPeers } from "./voiceActions";
import { relayedBroadcast, relayedVideo } from "./stageActions";
import { sealState, sealView } from "./sealView";
import { diagnosticsDocument, encryptionStatus, linkSecurity } from "./voiceStats";
import type { EncryptionStatus, LinkSecurity } from "./voiceStats";
import type { PingSample } from "./voicePopover";

type Stat = Record<string, unknown>;

export type LinkSample = { userId: Id | null; state: string; stats: Stat[]; security: LinkSecurity | null };

export async function sampleLinks(): Promise<LinkSample[]> {
  const read = await Promise.all(
    voiceStatsPeers().map(async ({ userId, link }) => {
      try {
        const report = await link.getStats();
        const stats: Stat[] = [];
        report.forEach((stat: Stat) => stats.push(stat));
        const sample: LinkSample = { userId, state: link.connectionState, stats, security: linkSecurity(stats) };
        return sample;
      } catch {
        return null;
      }
    }),
  );
  return read.filter((sample): sample is LinkSample => sample !== null);
}

export function relaySecure(): boolean {
  return get(app).baseUrl.startsWith("https:");
}

export function videoRelayed(): boolean {
  const { voice, watching, screenSharing, cameraOn } = get(app);
  return (
    watching.some((entry) => relayedVideo(voice, entry.userId)) ||
    ((screenSharing || cameraOn) && relayedBroadcast(voice))
  );
}

export function currentEncryption(samples: readonly LinkSample[]): EncryptionStatus {
  const { voice } = get(app);
  return encryptionStatus({
    mode: voice.mode,
    transport: voice.transport,
    relayedPeers: voice.relayPeers.length,
    videoRelayed: videoRelayed(),
    relaySecure: relaySecure(),
    links: samples.map((sample) => sample.security),
    seal: voice.encrypted === true ? sealView(get(sealState)) : null,
  });
}

export function rawDump(samples: readonly LinkSample[]): string {
  return JSON.stringify(
    samples.map((sample) => ({ peer: sample.userId ?? "sfu", state: sample.state, stats: sample.stats })),
    null,
    2,
  );
}

function fileStamp(at: number): string {
  return new Date(at).toISOString().replace(/[:.]/g, "-");
}

export function exportDiagnostics(
  samples: readonly LinkSample[],
  latency: readonly PingSample[],
  outboundLossPercent: number | null,
): string {
  const state = get(app);
  const now = Date.now();
  const participants = Object.values(state.voiceStates).filter(
    (presence) => state.voice.channelId !== null && presence.channelId === state.voice.channelId,
  ).length;
  const body = diagnosticsDocument({
    exportedAt: now,
    mode: state.voice.mode,
    transport: state.voice.transport,
    link: state.voice.link,
    participants,
    relayedPeers: state.voice.relayPeers.length,
    quality: state.voice.quality,
    outboundLossPercent,
    latency,
    encryption: currentEncryption(samples),
    links: samples.map((sample) => ({ sfu: sample.userId === null, state: sample.state, stats: sample.stats })),
  });
  const text = JSON.stringify(body, null, 2);
  saveBlob(new Blob([text], { type: "application/json" }), `rcord-diagnostic-vocal-${fileStamp(now)}.json`);
  return text;
}
