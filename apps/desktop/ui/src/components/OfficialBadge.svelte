<script lang="ts">
  import Icon from "./Icon.svelte";

  type Props = { compact?: boolean; kind?: "system" | "bot" };

  let { compact = false, kind = "system" }: Props = $props();
</script>

<span
  class="official"
  class:compact
  data-testid={kind === "bot" ? "official-bot-badge" : "official-badge"}
  title={kind === "bot" ? "Robot officiel de cette instance rcord" : "Compte officiel de cette instance rcord"}
  role="img"
  aria-label={kind === "bot" ? "Robot officiel de l'instance" : "Compte système officiel"}
>
  <Icon name="shield-check" size={compact ? 10 : 12} />
  <span aria-hidden="true">{kind === "bot" ? "OFFICIEL" : "SYSTÈME"}</span>
</span>

<style>
  .official {
    display: inline-flex;
    flex: none;
    align-items: center;
    align-self: center;
    gap: 3px;
    padding: 1px 6px 1px 4px;
    border: 1px solid color-mix(in srgb, var(--rcord-brand, #6366f1) 60%, transparent);
    border-radius: var(--rcord-radius-pill, 999px);
    background-image: var(--rcord-brand-gradient, linear-gradient(135deg, #4f46e5, #7c3aed));
    color: #fff;
    font-size: 0.625rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    line-height: 1.5;
    white-space: nowrap;
    box-shadow: 0 0 0 1px color-mix(in srgb, #fff 12%, transparent) inset;
  }
  .compact {
    padding: 0 5px 0 3px;
    font-size: 0.5625rem;
  }
</style>
