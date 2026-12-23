<script lang="ts" generics="T">
  import { segPill } from "../../ui/segPill";

  let {
    options,
    value,
    onpick,
    label,
    mono = false,
  }: { options: { value: T; label: string }[]; value: T; onpick: (v: T) => void; label: string; mono?: boolean } = $props();
</script>

<div class={["seg small", { mono }]} role="group" aria-label={label} {@attach segPill}>
  {#each options as o (o.label)}
    <button class={{ active: o.value === value }} aria-pressed={o.value === value} onclick={() => onpick(o.value)}>{o.label}</button>
  {/each}
</div>

<style>
  .seg {
    flex: none;
  }

  .seg button {
    white-space: nowrap;
    height: 28px;
    padding: 0 11px;
    font-size: 12px;
  }

  .mono button {
    font-family: ui-monospace, Consolas, monospace;
  }
</style>
