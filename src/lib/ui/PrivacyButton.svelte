<script lang="ts">
  import { Eye, EyeOff } from "@lucide/svelte";
  import { privacy, togglePrivacy } from "./privacy.svelte";

  let { compact = false }: { compact?: boolean } = $props();
</script>

<button class={["btn-ghost", { icon: compact }]} aria-pressed={privacy.on} title={privacy.on ? "Show names" : "Blur names"} aria-label={privacy.on ? "Show names" : "Blur names"} onclick={togglePrivacy}>
  {#if privacy.on}<EyeOff size={14} />{:else}<Eye size={14} />{/if}
  {#if !compact}{privacy.on ? "Show names" : "Blur names"}{/if}
</button>
