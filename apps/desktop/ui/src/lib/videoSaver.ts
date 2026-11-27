export const SAVER_VIDEO_SCALE = 0.4;
export const SAVER_FLOOR_BPS = 150_000;

export function scaledBitrate(bitrate: number, saver: boolean): number {
  return saver ? Math.max(SAVER_FLOOR_BPS, Math.round(bitrate * SAVER_VIDEO_SCALE)) : bitrate;
}
