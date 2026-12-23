<script lang="ts">
  import { Tween } from "svelte/motion";
  import { cubicOut } from "svelte/easing";

  let { value, format = (n: number) => Math.round(n).toLocaleString() }: { value: number | string | null; format?: (n: number) => string } = $props();

  const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const tween = new Tween(0, { duration: reduce ? 0 : 700, easing: cubicOut });

  $effect(() => {
    if (typeof value === "number") tween.target = value;
  });
</script>

{#if typeof value === "number"}{format(tween.current)}{:else}{value ?? "—"}{/if}
