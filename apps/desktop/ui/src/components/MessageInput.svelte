<script lang="ts">
  import { app, postMessage } from "../lib/store";

  let content = $state("");
  let sending = $state(false);

  const channel = $derived(
    $app.channels.find((entry) => entry.id === $app.activeChannelId) ?? null,
  );

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (sending || content.trim() === "") {
      return;
    }
    sending = true;
    const sent = await postMessage(content);
    sending = false;
    if (sent) {
      content = "";
    }
  }
</script>

<form class="input" onsubmit={submit}>
  <input
    type="text"
    bind:value={content}
    maxlength="4000"
    disabled={channel === null}
    aria-label="Message"
    placeholder={channel ? `Envoyer un message dans #${channel.name}` : "Sélectionnez un salon"}
  />
  <button type="submit" disabled={channel === null || sending || content.trim() === ""}>
    Envoyer
  </button>
</form>

<style>
  .input {
    display: flex;
    gap: 8px;
    padding: 12px;
  }
  input {
    flex: 1;
    padding: 10px;
    border: 0;
    border-radius: 8px;
    background: #383a40;
    color: inherit;
  }
  button {
    padding: 10px 16px;
    border: 0;
    border-radius: 8px;
    background: #5865f2;
    color: #fff;
    cursor: pointer;
  }
  button:disabled,
  input:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
