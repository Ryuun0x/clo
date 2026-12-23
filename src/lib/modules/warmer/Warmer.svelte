<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onDestroy } from "svelte";
  import { Check, CircleAlert, Search, Shirt } from "@lucide/svelte";
  import { accounts, labelOf } from "../accounts/store.svelte";

  type Look = { userId: number; name: string; avatarType: string; items: string[] };
  type Warmed = { name: string; ok: boolean; worn: number; gotFree: number; skipped: string[]; error: string | null };

  let source = $state("");
  let look = $state<Look | null>(null);
  let looking = $state(false);
  let getFree = $state(true);
  let picked = $state(new Set<number>());
  let busy = $state(false);
  let done = $state(0);
  let results = $state<Warmed[]>([]);
  let notice = $state("");

  const ready = $derived(accounts.filter((a) => a.cookie === "valid"));

  const unlisten = listen<{ type: string }>("core://event", (e) => {
    if (e.payload.type === "accountWarmed") done += 1;
  });
  onDestroy(() => unlisten.then((u) => u()));

  async function preview(e?: SubmitEvent) {
    e?.preventDefault();
    if (!source.trim()) return;
    looking = true;
    notice = "";
    try {
      look = await invoke<Look>("warmer_look", { source });
    } catch (err) {
      look = null;
      notice = String(err);
    } finally {
      looking = false;
    }
  }

  function useAccount(e: Event & { currentTarget: HTMLSelectElement }) {
    source = e.currentTarget.value;
    e.currentTarget.value = "";
    preview();
  }

  function toggle(id: number) {
    const next = new Set(picked);
    if (!next.delete(id)) next.add(id);
    picked = next;
  }

  async function dress() {
    if (!look) return;
    busy = true;
    done = 0;
    results = [];
    notice = "";
    try {
      results = await invoke<Warmed[]>("warmer_apply", { sourceUserId: look.userId, ids: [...picked], getFree });
      const ok = results.filter((r) => r.ok).length;
      notice = `Dressed ${ok} of ${results.length} account${results.length === 1 ? "" : "s"} as ${look.name}`;
    } catch (err) {
      notice = String(err);
    } finally {
      busy = false;
    }
  }
</script>

<section class="card page-head">
  <div class="icon-tile"><Shirt size={20} /></div>
  <div class="title">
    <h1>Account Warmer</h1>
    <p>{notice || "Dress your accounts in one look, so fresh accounts don't all look new"}</p>
  </div>
</section>

<section class="grid">
  <div class="card look">
    <h2 class="card-title">1 · The look</h2>
    <form class="find" onsubmit={preview}>
      <input class="field" placeholder="Roblox username or user id" bind:value={source} />
      <button class="btn-light" disabled={looking || !source.trim()}><Search size={14} /> {looking ? "Looking..." : "Preview"}</button>
    </form>
    {#if accounts.length}
      <select class="field" onchange={useAccount} aria-label="Copy one of your accounts">
        <option value="" hidden>or copy one of your accounts...</option>
        {#each accounts as a (a.id)}<option value={String(a.userId)}>{labelOf(a)}</option>{/each}
      </select>
    {/if}

    {#if look}
      <div class="preview pop">
        <div class="who">
          <strong>{look.name}</strong>
          <span>{look.avatarType} · {look.items.length} item{look.items.length === 1 ? "" : "s"} · body colors and scales</span>
        </div>
        <div class="chips">
          {#each look.items as item, i (i)}<span>{item}</span>{/each}
        </div>
      </div>
    {:else}
      <p class="hint">Any public avatar works. Its avatar type, body colors, body scales and worn items are copied.</p>
    {/if}
  </div>

  <div class="card targets">
    <div class="list-head">
      <h2 class="card-title">2 · Who wears it</h2>
      <div class="tools">
        <button class="btn-ghost" onclick={() => (picked = new Set(ready.map((a) => a.id)))}>All</button>
        <button class="btn-ghost" onclick={() => (picked = new Set())}>Clear</button>
      </div>
    </div>
    {#if ready.length === 0}
      <p class="hint">Accounts with a valid cookie show up here.</p>
    {:else}
      <ul class="stagger">
        {#each ready as a, i (a.id)}
          <li style="--i: {i}">
            <label>
              <input type="checkbox" checked={picked.has(a.id)} onchange={() => toggle(a.id)} />
              <span class="secret">{labelOf(a)}</span>
              <small class="secret">{a.displayName}</small>
            </label>
          </li>
        {/each}
      </ul>
    {/if}
    <label class="free">
      <div>
        <strong>Get free items they don't own</strong>
        <span>Only items priced at 0 Robux. Robux is never spent.</span>
      </div>
      <input type="checkbox" role="switch" class="switch" bind:checked={getFree} />
    </label>
    <button class="btn-light go" disabled={!look || picked.size === 0 || busy} onclick={dress}>
      <Shirt size={14} />
      {busy ? `Dressing ${Math.min(done + 1, picked.size)} of ${picked.size}...` : `Dress ${picked.size} account${picked.size === 1 ? "" : "s"}`}
    </button>
  </div>
</section>

{#if results.length}
  <section class="card results">
    <h2 class="card-title">Results</h2>
    <ul class="stagger">
      {#each results as r, i (i)}
        <li style="--i: {i}" class={{ bad: !r.ok }}>
          {#if r.ok}<Check size={14} />{:else}<CircleAlert size={14} />{/if}
          <strong>{r.name}</strong>
          {#if r.ok}
            <span>wearing {r.worn}{r.gotFree ? `, got ${r.gotFree} free` : ""}{r.skipped.length ? ` · not owned: ${r.skipped.join(", ")}` : ""}</span>
          {:else}
            <span>{r.error}</span>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
    align-items: start;
  }

  .look,
  .targets {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .card-title {
    margin: 0;
  }

  .find {
    display: flex;
    gap: 8px;
  }

  .find .field {
    flex: 1;
  }

  .hint {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--faint);
  }

  .preview {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--card-inner);
  }

  .who {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .who span {
    font-size: 12px;
    color: var(--faint);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .chips span {
    padding: 4px 10px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
    font-size: 11px;
    color: var(--muted);
  }

  .list-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .tools {
    display: flex;
    gap: 2px;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .targets ul {
    max-height: 280px;
    overflow-y: auto;
  }

  .targets li label {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 2px;
    border-top: 1px solid var(--line);
    cursor: pointer;
  }

  .targets li small {
    margin-left: auto;
    font-size: 11px;
    color: var(--faint);
  }

  .free {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 0 2px;
    border-top: 1px solid var(--line);
    cursor: pointer;
  }

  .free div {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .free span {
    font-size: 11px;
    color: var(--faint);
  }

  .go {
    align-self: flex-end;
  }

  .results ul li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 0;
    border-top: 1px solid var(--line);
    font-size: 13px;
  }

  .results li span {
    color: var(--muted);
    font-size: 12px;
  }

  .results li.bad :global(svg),
  .results li.bad span {
    color: var(--bad);
  }
</style>
