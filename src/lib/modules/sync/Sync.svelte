<script lang="ts">
  import { CircleAlert, Keyboard, MousePointerClick, Square, Timer } from "@lucide/svelte";
  import Picker from "../accounts/Picker.svelte";
  import { accounts, labelOf, type Account } from "../accounts/store.svelte";
  import { launcher } from "../launcher/store.svelte";
  import Hotkey from "../settings/Hotkey.svelte";
  import Num from "../settings/Num.svelte";
  import { saveSync, switchSync, sync } from "./store.svelte";

  const isOpen = (a: Account) => launcher.running.includes(a.id);
  const main = $derived(accounts.find((a) => a.id === sync.settings.main));
  const mains = $derived(accounts.filter((a) => isOpen(a) || a.id === sync.settings.main));
  const list = $derived(accounts.filter((a) => a.id !== sync.settings.main && (isOpen(a) || sync.settings.followers.includes(a.id))));
  const ready = $derived(list.filter((a) => isOpen(a) && sync.settings.followers.includes(a.id)).length);

  const said = $derived.by(() => {
    if (sync.notice) return sync.notice;
    if (sync.last) return `Last click: ${sync.last.done} of ${sync.last.total} windows`;
    return sync.on ? "Click in the main window. The others follow, one after another." : "Click in one window and Clo repeats it in the others";
  });

  const note = (a: Account) => (isOpen(a) ? undefined : { text: "Not open" });
</script>

<section class="card page-head">
  <div class="icon-tile"><MousePointerClick size={20} /></div>
  <div class="title">
    <h1>Click Sync</h1>
    <p aria-live="polite">{said}</p>
  </div>
  {#if sync.on}
    <button class="btn-ghost danger tall" onclick={() => switchSync(false)}><Square size={12} /> Turn off</button>
  {:else}
    <button class="btn-light" disabled={!main || !isOpen(main) || !ready} onclick={() => switchSync(true)}><MousePointerClick size={14} /> Turn on</button>
  {/if}
</section>

{#if sync.last?.otherSize}
  <p class="warn pop"><CircleAlert size={14} /> {sync.last.otherSize} window{sync.last.otherSize === 1 ? " has" : "s have"} a different size than the main one, so buttons may sit in another spot.</p>
{/if}

<section class="grid">
  <div class="card col">
    <h2 class="card-title">1 · You click here</h2>
    <select class="field" aria-label="Main account" value={sync.settings.main ?? ""} disabled={sync.on} onchange={(e) => saveSync({ main: Number(e.currentTarget.value) || null })}>
      <option value="">Pick the main account</option>
      {#each mains as a (a.id)}
        <option value={a.id}>{labelOf(a)}{isOpen(a) ? "" : " (not open)"}</option>
      {/each}
    </select>

    <div class="opt">
      <Keyboard size={16} />
      <div>
        <strong>On and off key</strong>
        <span class={{ bad: sync.hotkeyTaken }}>{sync.hotkeyTaken ? "Already in use. Pick another." : "Works from any window."}</span>
      </div>
      <Hotkey value={sync.settings.hotkey} disabled={sync.on} onpick={(hotkey) => saveSync({ hotkey })} />
    </div>
    <div class="opt">
      <Timer size={16} />
      <div>
        <strong>Pause</strong>
        <span>Raise it if clicks are missed.</span>
      </div>
      <Num label="Pause" unit="ms" min={20} max={500} step={10} value={sync.settings.pauseMs} onchange={(v) => saveSync({ pauseMs: v ?? 50 })} />
    </div>
    <p class="hint">Left clicks only. Your mouse is held while Clo clicks, and one wrong click goes to every window.</p>
  </div>

  <div class="card col">
    <h2 class="card-title">2 · These follow</h2>
    <Picker {list} bind:picked={() => sync.settings.followers, (followers) => saveSync({ followers })} disabled={sync.on} {note} />
  </div>
</section>

<style>
  .grid {
    display: grid;
    grid-template-columns: 360px minmax(0, 1fr);
    gap: 16px;
    align-items: start;
  }

  .col {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .card-title {
    margin: 0;
  }

  .opt {
    display: flex;
    align-items: center;
    gap: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
    font-size: 13px;
  }

  .opt > :global(svg) {
    flex: none;
    color: var(--accent);
  }

  .opt div:first-of-type {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
  }

  .opt span {
    font-size: 11px;
    color: var(--faint);
  }

  .opt .bad {
    color: var(--bad);
  }

  .hint {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--faint);
  }

  .warn {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: 12.5px;
    color: var(--warn);
  }

  @media (max-width: 1080px) {
    .grid {
      grid-template-columns: 320px minmax(0, 1fr);
    }
  }
</style>
