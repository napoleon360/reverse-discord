<script lang="ts">
  import type { PieceKind, Side } from "../../lib/games/chessView";

  type Props = { kind: PieceKind; side: Side };

  let { kind, side }: Props = $props();

  const BASE = "M23 77h54a4 4 0 0 1 4 4v5a3 3 0 0 1-3 3H22a3 3 0 0 1-3-3v-5a4 4 0 0 1 4-4z";
</script>

<svg class="piece" class:black={side === "black"} viewBox="0 0 100 100" aria-hidden="true" focusable="false">
  {#if kind === "p"}
    <circle class="body" cx="50" cy="29" r="13" />
    <path class="body" d="M36 46h28l-3 5H39z" />
    <path class="body" d="M40 51c0 10-4 18-11 26h42c-7-8-11-16-11-26z" />
  {:else if kind === "r"}
    <path class="body" d="M28 18h9v8h7v-8h12v8h7v-8h9v16l-6 6v26l6 8H28l6-8V40l-6-6z" />
    <path class="line" d="M34 40h32M34 66h32" />
  {:else if kind === "n"}
    <path
      class="body"
      d="M31 77c0-12 5-20 13-27-5 0-11 2-16 5-5 2-10-1-9-7 1-5 8-11 13-17 4-5 6-10 7-15l5 6c4-2 9-2 13 0 12 6 19 20 18 38-1 8-3 13-3 17z"
    />
    <circle class="eye" cx="44" cy="32" r="3" />
    <path class="line" d="M60 27c6 6 9 15 9 26" />
  {:else if kind === "b"}
    <circle class="body" cx="50" cy="14" r="6" />
    <path class="body" d="M50 21c-12 9-18 21-14 32 2 6 8 9 14 9s12-3 14-9c4-11-2-23-14-32z" />
    <path class="line" d="M55 31l-10 11M43 52h14" />
    <path class="body" d="M36 64h28l-3 5H39z" />
    <path class="body" d="M40 69c-1 3-4 6-8 8h36c-4-2-7-5-8-8z" />
  {:else if kind === "q"}
    <circle class="body" cx="17" cy="30" r="6" />
    <circle class="body" cx="33" cy="20" r="6" />
    <circle class="body" cx="50" cy="15" r="6" />
    <circle class="body" cx="67" cy="20" r="6" />
    <circle class="body" cx="83" cy="30" r="6" />
    <path class="body" d="M20 35l11 30 3-37 10 35 6-38 6 38 10-35 3 37 11-30-8 34H28z" />
    <path class="body" d="M28 69h44l-3 8H31z" />
    <path class="line" d="M30 70h40" />
  {:else}
    <path class="body" d="M46 6h8v7h7v8h-7v9h-8v-9h-7v-8h7z" />
    <path class="body" d="M50 31c-13 0-24 6-24 17 0 9 7 14 8 21h32c1-7 8-12 8-21 0-11-11-17-24-17z" />
    <path class="body" d="M32 69h36l-2 8H34z" />
    <path class="line" d="M35 69h30M50 34v12" />
  {/if}
  <path class="body" d={BASE} />
</svg>

<style>
  .piece {
    display: block;
    width: 100%;
    height: 100%;
    overflow: visible;
    pointer-events: none;
    filter: drop-shadow(0 1px 1px var(--rcord-piece-shadow));
  }
  .body {
    fill: var(--rcord-piece-white);
    stroke: var(--rcord-piece-white-edge);
    stroke-width: 3;
    stroke-linejoin: round;
  }
  .line {
    fill: none;
    stroke: var(--rcord-piece-white-edge);
    stroke-width: 3;
    stroke-linecap: round;
  }
  .eye {
    fill: var(--rcord-piece-white-edge);
  }
  .black .body {
    fill: var(--rcord-piece-black);
    stroke: var(--rcord-piece-black-edge);
  }
  .black .line {
    stroke: var(--rcord-piece-black-detail);
  }
  .black .eye {
    fill: var(--rcord-piece-black-detail);
  }
</style>
