<script lang="ts">
  type Props = {
    placeholder: string;
    disabled?: boolean;
    label?: string;
    onsend: (content: string) => Promise<boolean>;
  };

  let { placeholder, disabled = false, label = "Message", onsend }: Props = $props();

  let content = $state("");
  let sending = $state(false);
  let field = $state<HTMLTextAreaElement | undefined>(undefined);

  const rows = $derived(Math.min(Math.max(content.split("\n").length, 1), 8));

  async function send(): Promise<void> {
    if (sending || disabled || content.trim() === "") {
      return;
    }
    sending = true;
    const sent = await onsend(content);
    sending = false;
    if (sent) {
      content = "";
    }
    field?.focus();
  }

  function onSubmit(event: SubmitEvent): void {
    event.preventDefault();
    void send();
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      void send();
    }
  }
</script>

<form class="composer" onsubmit={onSubmit}>
  <textarea
    bind:this={field}
    bind:value={content}
    {rows}
    maxlength="4000"
    {disabled}
    aria-label={label}
    {placeholder}
    onkeydown={onKey}
  ></textarea>
  <button type="submit" disabled={disabled || sending || content.trim() === ""}>Envoyer</button>
</form>

<style>
  .composer {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    padding: 0 16px 16px;
  }
  textarea {
    flex: 1;
    padding: 10px 12px;
    border: 0;
    border-radius: 8px;
    background: #383a40;
    color: inherit;
    font: inherit;
    line-height: 1.35;
    resize: none;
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
  textarea:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
