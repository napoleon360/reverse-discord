export class Reply {
  private constructor();
  free(): void;
  readonly verdict: string;
  readonly group_info: string | undefined;
  readonly ratchet_tree: string | undefined;
  readonly commit: string | undefined;
  readonly welcome: string | undefined;
}

export class Senders {
  private constructor();
  free(): void;
  readonly epoch: bigint;
  readonly own: number;
  readonly leaves: Uint32Array;
  readonly users: string[];
  readonly signers: Uint8Array;
  readonly authenticator: Uint8Array;
  take_keys(): Uint8Array;
}

export class VoiceMls {
  private constructor();
  free(): void;
  static open(user_id: string): VoiceMls | undefined;
  key_package(): string;
  signature_key(): string;
  status(): string;
  group_id(): string | undefined;
  epoch(): bigint | undefined;
  admission(): bigint | undefined;
  authenticator(): string | undefined;
  members(): string[];
  senders(): Senders | undefined;
  external_sender(signature_key: string, identity: string): Reply;
  create(group_id: string): Reply;
  welcome(group_id: string, epoch: bigint, welcome: string, confirmation_tag: string): Reply;
  proposals(group_id: string, epoch: bigint, proposals: string[], committer: string, roster: string[]): Reply;
  commit(group_id: string, epoch: bigint, commit: string): Reply;
  rejected(): Reply;
}

export function initSync(module: { module: WebAssembly.Module | BufferSource }): unknown;

export default function init(module_or_path?: { module_or_path: WebAssembly.Module | BufferSource | Promise<Response> | Response | URL | string }): Promise<unknown>;
