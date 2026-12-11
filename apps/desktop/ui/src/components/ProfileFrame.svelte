<script lang="ts">
  import { FRAME_ITEMS } from "../lib/cosmetics";

  type Props = { id: string | null | undefined };

  let { id }: Props = $props();

  const item = $derived(FRAME_ITEMS.find((entry) => entry.id === id) ?? null);
</script>

{#if item !== null}
  <span
    class="rcord-frame"
    data-frame={item.id}
    aria-hidden="true"
    data-testid="profile-frame"
    style:--frame-a={item.colors[0]}
    style:--frame-b={item.colors[1]}
  ></span>
{/if}

<style>
  .rcord-frame {
    position: absolute;
    inset: 0;
    z-index: 3;
    box-sizing: border-box;
    border-radius: inherit;
    pointer-events: none;
  }
  [data-frame="gilded"] {
    padding: 3px;
    background: linear-gradient(135deg, var(--frame-a), var(--frame-b) 35%, var(--frame-a) 60%, var(--frame-b));
    mask:
      linear-gradient(#000 0 0) content-box exclude,
      linear-gradient(#000 0 0);
  }
  [data-frame="double"] {
    border: 2px solid var(--frame-a);
  }
  [data-frame="double"]::after {
    position: absolute;
    inset: 3px;
    border: 1px solid var(--frame-b);
    border-radius: inherit;
    content: "";
  }
  [data-frame="ornate"] {
    border: 2px solid var(--frame-b);
    background:
      radial-gradient(circle at 0 0, var(--frame-a) 0 9px, transparent 10px),
      radial-gradient(circle at 100% 0, var(--frame-a) 0 9px, transparent 10px),
      radial-gradient(circle at 0 100%, var(--frame-a) 0 9px, transparent 10px),
      radial-gradient(circle at 100% 100%, var(--frame-a) 0 9px, transparent 10px);
  }
  [data-frame="neon_line"] {
    border: 2px solid var(--frame-a);
    box-shadow:
      0 0 6px var(--frame-a),
      inset 0 0 6px var(--frame-b);
  }
  [data-frame="dotted"] {
    border: 3px dotted var(--frame-a);
  }
  [data-frame="engraved"] {
    border: 4px ridge var(--frame-a);
  }
  @media (forced-colors: active) {
    .rcord-frame {
      display: none;
    }
  }
</style>
