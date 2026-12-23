<script lang="ts">
  import { Keyboard, X } from "@lucide/svelte";
  import Row from "../Row.svelte";
  import Num from "../Num.svelte";
  import { settings, saveLaunch, saveStopping, type Launch, type Stopping } from "../store.svelte";

  const stopping = $derived(settings.stopping as Stopping);
  const launch = $derived(settings.launch as Launch);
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
    saveStopping({ panicHotkey: parts.join("+") });
  }

  const local = (ms: number | null) => {
    if (!ms) return "";
    const d = new Date(ms);
    return new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 16);
  };

  const when = (ms: number | null) => (ms ? new Date(ms).toLocaleString([], { dateStyle: "medium", timeStyle: "short" }) : "");
</script>

<h2>Stopping</h2>
<div class="card">
  <Row title="Panic hotkey" text="Closes every client Clo launched, from anywhere in Windows." status={stopping.panicHotkey ? `Set to ${stopping.panicHotkey}` : ""}>
    <button class={["btn-ghost hotkey", { listening }]} onclick={() => (listening = true)} onkeydown={(e) => listening && capture(e)} onblur={() => (listening = false)}>
      <Keyboard size={13} /> {listening ? "Press keys..." : (stopping.panicHotkey ?? "Click to set")}
    </button>
    {#if stopping.panicHotkey}
      <button class="btn-ghost icon" aria-label="Clear panic hotkey" onclick={() => saveStopping({ panicHotkey: null })}><X size={13} /></button>
    {/if}
  </Row>
  <Row title="Close grace" text="Asks each client to close, then ends it after this many seconds.">
    <Num label="Close grace" unit="s" min={0} max={60} value={launch.closeGraceSecs} onchange={(v) => saveLaunch({ closeGraceSecs: v ?? 5 })} />
  </Row>
  <Row title="Close all clients at" text="Closes every launched client at this time, with no rejoin." status={stopping.closeAllAtMs ? `Closing at ${when(stopping.closeAllAtMs)}` : ""}>
    <input class="field time" type="datetime-local" aria-label="Close all clients at" value={local(stopping.closeAllAtMs)} onchange={(e) => saveStopping({ closeAllAtMs: e.currentTarget.value ? new Date(e.currentTarget.value).getTime() : null })} />
    {#if stopping.closeAllAtMs}
      <button class="btn-ghost icon" aria-label="Cancel close all" onclick={() => saveStopping({ closeAllAtMs: null })}><X size={13} /></button>
    {/if}
  </Row>
  <Row title="Shut down the PC" text="Uses Windows' own shutdown timer, so it happens even if Clo closes." status={stopping.shutdownAtMs ? `Shutting down at ${when(stopping.shutdownAtMs)}` : ""}>
    <input class="field time" type="datetime-local" aria-label="Shut down the PC at" value={local(stopping.shutdownAtMs)} onchange={(e) => saveStopping({ shutdownAtMs: e.currentTarget.value ? new Date(e.currentTarget.value).getTime() : null })} />
    {#if stopping.shutdownAtMs}
      <button class="btn-ghost icon" aria-label="Cancel shutdown" onclick={() => saveStopping({ shutdownAtMs: null })}><X size={13} /></button>
    {/if}
  </Row>
</div>

<style>
  .hotkey {
    min-width: 130px;
    justify-content: center;
    font-family: ui-monospace, Consolas, monospace;
  }

  .listening {
    color: var(--text);
    border-color: var(--accent, rgba(255, 255, 255, 0.3));
  }

  .time {
    height: 34px;
    padding: 0 10px;
    color-scheme: dark;
  }
</style>
