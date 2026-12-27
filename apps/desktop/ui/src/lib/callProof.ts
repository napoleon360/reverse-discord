import type { SealHolder, SealProof } from "./mediaCipher";

export type ProofView = { code: string[]; prints: Map<number, string[]> };

export const CODE_BLOCKS = 6;

const BLOCK_BYTES = 5;
const BLOCK_DIGITS = 5;
const CODE_LABEL = "rcord call code 1";
const PRINT_LABEL = "rcord call print 1";

export function blocksOf(digest: Uint8Array): string[] {
  return Array.from({ length: CODE_BLOCKS }, (_, block) =>
    String(
      digest
        .subarray(block * BLOCK_BYTES, (block + 1) * BLOCK_BYTES)
        .reduce((value, byte) => value * 256 + byte, 0) %
        10 ** BLOCK_DIGITS,
    ).padStart(BLOCK_DIGITS, "0"),
  );
}

async function digestOf(label: string, parts: readonly Uint8Array[]): Promise<Uint8Array> {
  const named = new TextEncoder().encode(label);
  const joined = new Uint8Array(parts.reduce((total, part) => total + part.length, named.length));
  joined.set(named);
  let cursor = named.length;
  for (const part of parts) {
    joined.set(part, cursor);
    cursor += part.length;
  }
  return new Uint8Array(await crypto.subtle.digest("SHA-256", joined));
}

export async function callCode(authenticator: Uint8Array): Promise<string[]> {
  return blocksOf(await digestOf(CODE_LABEL, [authenticator]));
}

export async function holderPrint(holder: Pick<SealHolder, "user" | "key">): Promise<string[]> {
  const account = new Uint8Array(8);
  new DataView(account.buffer).setBigUint64(0, BigInt(holder.user));
  return blocksOf(await digestOf(PRINT_LABEL, [account, holder.key]));
}

export async function readProof(proof: SealProof): Promise<ProofView> {
  const [code, ...prints] = await Promise.all([
    callCode(proof.authenticator),
    ...proof.holders.map((holder) => holderPrint(holder)),
  ]);
  return { code, prints: new Map(proof.holders.map((holder, index) => [holder.leaf, prints[index]])) };
}

export function spoken(blocks: readonly string[]): string {
  return blocks.map((block) => [...block].join(" ")).join(", ");
}
