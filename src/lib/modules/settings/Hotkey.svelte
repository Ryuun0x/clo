<script lang="ts">
  import { Keyboard } from "@lucide/svelte";

  let { value, onpick, disabled = false }: { value: string | null; onpick: (keys: string) => void; disabled?: boolean } = $props();

  let listening = $state(false);

  const MODS = ["Control", "Shift", "Alt", "Meta"];

  function capture(e: KeyboardEvent) {
    e.preventDefault();
    if (e.key === "Escape") {
      listening = false;
      return;
    }
    if (MODS.includes(e.key)) return;
    const key = e.code.startsWith("Key") ? e.code.slice(3) : e.code.startsWith("Digit") ? e.code.slice(5) : e.key;
    const parts = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Win", key].filter(Boolean);
    listening = false;
    onpick(parts.join("+"));
  }
</script>

<button class={["btn-ghost", { listening }]} {disabled} onclick={() => (listening = true)} onkeydown={(e) => listening && capture(e)} onblur={() => (listening = false)}>
  <Keyboard size={13} /> {listening ? "Press keys..." : (value ?? "Click to set")}
</button>

<style>
  button {
    min-width: 130px;
    justify-content: center;
    font-family: ui-monospace, Consolas, monospace;
  }

  .listening {
    color: var(--text);
    border-color: var(--accent, rgba(255, 255, 255, 0.3));
  }
</style>
