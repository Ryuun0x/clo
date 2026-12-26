<script module lang="ts">
  let selected = $state(new Set<number>());
</script>

<script lang="ts">
  import { ask } from "../../ui/ask.svelte";
  import { Globe, Plus, PlugZap, Trash2, CheckCheck, X } from "@lucide/svelte";
  import { proxies, proxyStatus, addProxies, removeProxies, testProxies } from "./store.svelte";
  import { accounts } from "../accounts/store.svelte";

  let text = $state("");
  let notice = $state("");

  const users = (id: number) => accounts.filter((a) => a.proxyId === id).length;

  async function add() {
    try {
      const r = await addProxies(text);
      text = "";
      notice = `Added ${r.added}` + (r.duplicates ? `, ${r.duplicates} already in the list` : "") + (r.invalid.length ? `. Skipped ${r.invalid.join("; ")}` : "");
    } catch (err) {
      notice = String(err);
    }
  }

  async function test(ids?: number[]) {
    notice = "";
    try {
      const r = await testProxies(ids);
      notice = `Tested ${r.ok + r.failed}: ${r.ok} working, ${r.failed} failed`;
    } catch (err) {
      notice = String(err);
    }
  }

  async function remove() {
    const ids = [...selected];
    const inUse = ids.reduce((n, id) => n + users(id), 0);
    const sure = await ask({
      title: `Remove ${ids.length === 1 ? "this proxy" : `${ids.length} proxies`}?`,
      text: inUse ? `${inUse} account${inUse === 1 ? "" : "s"} will connect directly.` : "No account uses " + (ids.length === 1 ? "it." : "them."),
      yes: "Remove",
    });
    if (!sure) return;
    await removeProxies(ids);
    selected = new Set();
  }

  function toggle(id: number) {
    const next = new Set(selected);
    if (!next.delete(id)) next.add(id);
    selected = next;
  }
</script>

<div class="bar">
  <p>{notice || "Send each account's Roblox web requests through its own proxy."}</p>
  <button class="btn-light" disabled={proxies.length === 0 || proxyStatus.testing} onclick={() => test()}>
    <PlugZap size={14} /> {proxyStatus.testing ? "Testing..." : "Test all"}
  </button>
</div>

<section class="grid">
  <div class="card">
    <div class="list-head">
      <h2 class="card-title">Proxies</h2>
      <div class="tools">
        <button class="btn-ghost" onclick={() => (selected = new Set(proxies.map((p) => p.id)))}><CheckCheck size={13} /> All</button>
        <button class="btn-ghost" onclick={() => (selected = new Set())}><X size={13} /> Clear</button>
        <button class="btn-ghost" disabled={selected.size === 0 || proxyStatus.testing} onclick={() => test([...selected])}>
          <PlugZap size={13} /> Test
        </button>
        <button class="btn-ghost" disabled={selected.size === 0} onclick={remove}><Trash2 size={13} /> Remove</button>
      </div>
    </div>
    {#if proxies.length === 0}
      <div class="empty">
        <Globe size={22} />
        <strong>No proxies yet</strong>
        <span>Paste a list on the right to add them.</span>
      </div>
    {:else}
      <ul class="stagger">
        {#each proxies as p, i (p.id)}
          <li style="--i: {i}">
            <input type="checkbox" checked={selected.has(p.id)} onchange={() => toggle(p.id)} />
            <div class="who">
              <strong>{p.label}</strong>
              <span>{users(p.id)} account{users(p.id) === 1 ? "" : "s"}</span>
            </div>
            <span class="state {p.state}" title={p.error ?? ""}>
              <i></i>{p.state === "ok" ? `${p.latencyMs} ms` : p.state === "failed" ? "Failed" : "Not tested"}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="card add">
    <h2 class="card-title">Add proxies</h2>
    <textarea
      class="field"
      spellcheck="false"
      placeholder={"One per line:\nhost:port\nhost:port:user:pass\nsocks5://user:pass@host:port"}
      bind:value={text}
    ></textarea>
    <p class="hint">Saved encrypted to your Windows login. Tested against Roblox only, no other sites.</p>
    <button class="btn-light" disabled={!text.trim()} onclick={add}><Plus size={14} /> Add</button>
    <p class="hint">Assign proxies to accounts on the Accounts page. The Roblox game itself still connects directly.</p>
  </div>
</section>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .bar p {
    flex: 1;
    margin: 0;
    font-size: 12px;
    color: var(--muted);
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 340px;
    gap: 16px;
    align-items: start;
  }

  .list-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 8px;
  }

  .list-head .card-title {
    margin: 0;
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

  li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 4px;
    border-top: 1px solid var(--line);
  }

  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .who strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }

  .who span,
  .hint {
    font-size: 11px;
    color: var(--faint);
  }

  .state {
    font-size: 12px;
    color: var(--muted);
  }

  .state i {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 6px;
    border-radius: 50%;
    background: var(--faint);
  }

  .state.ok i {
    background: var(--ok);
  }

  .state.failed {
    color: var(--bad);
  }

  .state.failed i {
    background: var(--bad);
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 40px 0;
    color: var(--muted);
  }

  .empty strong {
    color: var(--text);
  }

  .empty span {
    font-size: 12px;
  }

  .add {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .add .card-title {
    margin: 0;
  }

  textarea.field {
    height: 160px;
    padding: 10px 12px;
    resize: vertical;
    font-family: ui-monospace, Consolas, monospace;
    font-size: 12px;
    line-height: 1.5;
  }

  .hint {
    margin: 0;
  }

  .add .btn-light {
    align-self: flex-end;
  }
</style>
