<script lang="ts">
  let { size = 24 }: { size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 48 48" aria-hidden="true">
  {#each [0, 90, 180, 270] as turn (turn)}
    <g transform="rotate({turn} 24 24)">
      <path class={{ lit: turn === 90 }} d="M12.5 4H17a5 5 0 0 1 5 5v11a2 2 0 0 1-2 2H9a5 5 0 0 1-5-5v-4.5A8.5 8.5 0 0 1 12.5 4Z" />
    </g>
  {/each}
</svg>

<style>
  svg {
    flex: none;
    overflow: visible;
  }

  path {
    fill: #36433c;
    transition:
      fill 200ms ease,
      transform 200ms var(--ease-out);
  }

  .lit {
    fill: #a9beb3;
  }

  @media (hover: hover) and (pointer: fine) {
    :global(.brand:hover) path {
      transform: translate(-1.5px, -1.5px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    :global(.brand:hover) path {
      transform: none;
    }
  }
</style>
