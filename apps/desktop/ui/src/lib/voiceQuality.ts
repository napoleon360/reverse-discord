export type QualityGrade = "good" | "fair" | "poor";

export type QualityColor = "green" | "yellow" | "red";

export const GOOD_RTT_MS = 150;
export const POOR_RTT_MS = 400;
export const GOOD_LOSS_PERCENT = 2;
export const POOR_LOSS_PERCENT = 8;
export const GOOD_JITTER_MS = 30;
export const POOR_JITTER_MS = 80;

export function gradeQuality(rttMs: number | null, lossPercent: number | null, jitterMs: number | null): QualityGrade {
  const rtt = rttMs ?? 0;
  const loss = lossPercent ?? 0;
  const jitter = jitterMs ?? 0;
  if (rtt > POOR_RTT_MS || loss > POOR_LOSS_PERCENT || jitter > POOR_JITTER_MS) {
    return "poor";
  }
  if (rtt > GOOD_RTT_MS || loss > GOOD_LOSS_PERCENT || jitter > GOOD_JITTER_MS) {
    return "fair";
  }
  return "good";
}

export function qualityColor(grade: QualityGrade | null): QualityColor {
  if (grade === "poor") {
    return "red";
  }
  return grade === "fair" ? "yellow" : "green";
}
