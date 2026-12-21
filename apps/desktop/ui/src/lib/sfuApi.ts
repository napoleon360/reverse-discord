import { idSegment, request } from "./api";
import type { SfuAnswer, SfuNegotiation } from "./api";
import { readCodecUpdates, readLimits, readSfuStats } from "./sfuStats";
import type { SfuStats } from "./sfuStats";

export type { SfuStats } from "./sfuStats";

export async function fetchSfuStats(): Promise<SfuStats> {
  return readSfuStats(await request<unknown>("GET", "/voice/sfu/stats"));
}

export async function negotiateSfu(body: SfuNegotiation): Promise<SfuAnswer> {
  const subscriptions = body.subscriptions.map((subscription) => {
    if (subscription.source === undefined) {
      return { mid: subscription.mid, user_id: idSegment(subscription.user_id) };
    }
    if (subscription.track === "audio") {
      return {
        mid: subscription.mid,
        user_id: idSegment(subscription.user_id),
        source: subscription.source,
        track: "audio",
      };
    }
    return {
      mid: subscription.mid,
      user_id: idSegment(subscription.user_id),
      source: subscription.source,
      quality: subscription.quality ?? "auto",
    };
  });
  const payload: Record<string, unknown> = {
    token: body.token ?? null,
    session: body.session ?? null,
    sdp: body.sdp ?? null,
    subscriptions,
  };
  if (body.sdp && body.publications !== undefined) {
    payload.publications = body.publications.map((publication) => {
      const listed: Record<string, string> = { mid: publication.mid, source: publication.source };
      if (publication.track === "audio") {
        listed.track = "audio";
      }
      if (publication.profile !== undefined && publication.profile !== "auto") {
        listed.profile = publication.profile;
      }
      return listed;
    });
  }
  if (body.sdp && body.codecs !== undefined) {
    payload.codecs = body.codecs;
  }
  const answer = await request<Record<string, unknown>>("POST", "/voice/sfu", payload);
  if (typeof answer.session !== "string") {
    throw new Error("Réponse du relais vocal illisible");
  }
  return {
    session: answer.session,
    sdp: typeof answer.sdp === "string" ? answer.sdp : null,
    codecs: readCodecUpdates(answer.codecs),
    limits: readLimits(answer.limits),
  };
}

