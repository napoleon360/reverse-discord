import assert from "node:assert/strict";
import { test } from "node:test";
import { renderComponent, sharedModule } from "./support/render.ts";
import { dispatch, enter, openVoiceRig } from "./support/voiceRig.ts";

const { store, shared } = await openVoiceRig();
const { app } = store;

function conversation(id: string, secret: boolean): void {
  app.update((state) => ({ ...state, dms: [{ id, is_group: false, recipients: [], ...(secret ? { is_encrypted: true } : {}) }] }) as unknown as typeof state);
}

test("a stroke never leaves for a conversation that turned secret", async () => {
  await enter(store, "70");
  dispatch("READY", { session_id: "s", user: { id: "1", username: "alice" } });
  const stroke = (id: string): boolean => shared.sendGatewayOp(14, { channel_id: id, op: { kind: "text", text: "lisible" }, seq: 1 });
  conversation("60", false);
  assert.equal(stroke("60"), true);
  conversation("60", true);
  assert.equal(stroke("60"), false);
  assert.equal(stroke("80"), true, "a board elsewhere goes on");
  shared.disconnectVoice();
});

test("the reminder of a secret message offers no note and says why", async () => {
  const { app: shown } = await sharedModule<typeof import("../src/lib/store.ts")>("lib/store");
  const target = { kind: "dm", dmId: "61", messageId: "9" };
  const render = (secret: boolean): Promise<string> => {
    shown.update((state) => ({ ...state, dms: [{ id: "61", is_group: false, recipients: [], ...(secret ? { is_encrypted: true } : {}) }] }) as unknown as typeof state);
    return renderComponent("ReminderModal", { target, onclose: () => undefined });
  };
  const ordinary = await render(false);
  assert.deepEqual([ordinary.includes('data-testid="reminder-note"'), ordinary.includes('data-testid="reminder-secret"')], [true, false]);
  const secret = await render(true);
  assert.deepEqual([secret.includes('data-testid="reminder-note"'), secret.includes("elle serait lisible par votre serveur")], [false, true]);
});
