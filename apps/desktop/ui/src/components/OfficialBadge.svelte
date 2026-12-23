<script lang="ts">
  import Icon from "./StartIcon.svelte";

  type Props = { compact?: boolean; tight?: boolean; kind?: "system" | "bot" };

  let { compact = false, tight = false, kind = "system" }: Props = $props();
</script>

<span
  class="official"
  class:compact
  class:tight
  data-testid={kind === "bot" ? "official-bot-badge" : "official-badge"}
  title={kind === "bot" ? "Robot officiel de cette instance rcord" : "Compte officiel de cette instance rcord"}
  role="img"
  aria-label={kind === "bot" ? "Robot officiel de l'instance" : "Compte système officiel"}
>
  <Icon name="shield-check" size={compact ? 10 : 12} />
  <span class="label" aria-hidden="true">{kind === "bot" ? "OFFICIEL" : "SYSTÈME"}</span>
</span>

<style>
  .official {
    display: inline-flex;
    flex: none;
    align-items: center;
    align-self: center;
    gap: 3px;
    padding: 1px 6px 1px 4px;
    border: 1px solid var(--rcord-accent);
    border-radius: 4px;
    background-color: var(--rcord-accent);
    color: var(--rcord-text-on-accent);
    font-size: 0.625rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    line-height: 1.5;
    white-space: nowrap;
  }
  :global(:root[data-rcord-contrast="high"]) .official {
    border-color: var(--rcord-text-on-accent);
  }
  .compact {
    padding: 0 5px 0 3px;
    font-size: 0.5625rem;
  }
  @media (max-width: 767px) {
    .tight {
      padding: 3px;
    }
    .tight .label {
      display: none;
    }
  }
</style>
