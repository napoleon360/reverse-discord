<script lang="ts">
  import { onDestroy } from "svelte";
  import { highlight, languageLabel, resolveLanguage } from "../lib/highlight";
  import { scrollFocus } from "../lib/scrollFocus";
  import Icon from "./Icon.svelte";

  type Props = { language: string | null; text: string };

  let { language, text }: Props = $props();

  const CONFIRM_MS = 1600;

  let copyState = $state<"idle" | "copied" | "failed">("idle");
  let timer: ReturnType<typeof setTimeout> | null = null;

  const resolved = $derived(resolveLanguage(language));
  const tokens = $derived(highlight(text, resolved));
  const label = $derived(languageLabel(language));

  async function copy(): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      copyState = "copied";
    } catch {
      copyState = "failed";
    }
    if (timer !== null) {
      clearTimeout(timer);
    }
    timer = setTimeout(() => {
      copyState = "idle";
      timer = null;
    }, CONFIRM_MS);
  }

  onDestroy(() => {
    if (timer !== null) {
      clearTimeout(timer);
    }
  });
</script>

<div class="codeblock" data-language={resolved ?? undefined} data-testid="code-block">
  <div class="code-head">
    <span class="code-language" data-testid="code-language">{label}</span>
    <button
      type="button"
      class="code-copy"
      class:done={copyState === "copied"}
      class:failed={copyState === "failed"}
      title="Copier le code"
      aria-label={copyState === "copied" ? "Code copié" : "Copier le code"}
      data-testid="code-copy"
      onclick={() => void copy()}
    >
      <Icon name={copyState === "copied" ? "check" : "copy"} size={13} />
      <span aria-live="polite">{copyState === "copied" ? "Copié !" : copyState === "failed" ? "Échec" : "Copier"}</span>
    </button>
  </div>
  <pre use:scrollFocus={`Code ${label}`}><code>{#each tokens as token, index (index)}{#if token.kind === "plain"}{token.text}{:else}<span class={`tok-${token.kind}`}>{token.text}</span>{/if}{/each}</code></pre>
</div>
