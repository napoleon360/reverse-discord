import type { Attachment } from "./api";

export const FORWARD_FILE_MAX_BYTES = 25 * 1024 * 1024;
export const FORWARD_TOTAL_MAX_BYTES = 50 * 1024 * 1024;
export const FORWARD_FILES_MAX = 10;

export type ForwardPlan = { copy: Attachment[]; skipped: Attachment[] };

export function planForward(
  attachments: readonly Attachment[],
  perFile = FORWARD_FILE_MAX_BYTES,
  total = FORWARD_TOTAL_MAX_BYTES,
): ForwardPlan {
  const copy: Attachment[] = [];
  const skipped: Attachment[] = [];
  let used = 0;
  for (const attachment of attachments) {
    const size = Math.max(attachment.size_bytes, 0);
    if (copy.length < FORWARD_FILES_MAX && size <= perFile && used + size <= total) {
      copy.push(attachment);
      used += size;
    } else {
      skipped.push(attachment);
    }
  }
  return { copy, skipped };
}

