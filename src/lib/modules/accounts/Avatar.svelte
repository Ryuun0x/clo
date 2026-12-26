<script lang="ts">
  let { src, size = 34 }: { src: string | null; size?: number } = $props();
</script>

{#if src}
  <img class="secret" {src} alt="" width={size} height={size} />
{:else}
  <span style="width: {size}px; height: {size}px"></span>
{/if}

<style>
  img,
  span {
    flex: none;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.08);
  }
</style>
