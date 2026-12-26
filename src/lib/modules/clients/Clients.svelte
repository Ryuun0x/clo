<script module lang="ts">
  let only = $state<"all" | "trouble">("all");
</script>

<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { AppWindow, Volume2, VolumeX, X } from "@lucide/svelte";
  import { segPill } from "../../ui/segPill";
  import { accounts, labelOf } from "../accounts/store.svelte";
  import { markOf } from "../accounts/marks.svelte";
  import { lasted, placeName } from "../accounts/history.svelte";
  import { hubOf, loadHubs } from "../bridge/store.svelte";
  import { closeClients, launcher } from "../launcher/store.svelte";
  import { relauncher } from "../relauncher/store.svelte";
  import { stateOf } from "../watcher/state";
  import { statusOf } from "../watcher/store.svelte";

  type Usage = { accountId: number; launchedAt: number; memoryMb: number | null; cpu: number | null };

  let usage = $state<Record<number, Usage>>({});
  let now = $state(Date.now());
  let muted = $state<number[]>([]);
  let notice = $state("");

  async function refresh() {
    now = Date.now();
    const list = await invoke<Usage[]>("clients_usage").catch(() => null);
    if (list) usage = Object.fromEntries(list.map((u) => [u.accountId, u]));
    loadHubs();
  }

  const loadMuted = async () => (muted = await invoke<number[]>("launcher_muted"));

  $effect(() => {
    refresh();
    const timer = setInterval(() => document.hidden || refresh(), 3000);
    return () => clearInterval(timer);
  });

  $effect(() => {
    void launcher.running.length;
    loadMuted();
  });

  const rows = $derived(
    accounts
      .filter((a) => launcher.running.includes(a.id) || launcher.waiting.includes(a.id) || relauncher.users[a.userId])
      .map((a) => ({ a, quiet: muted.includes(a.id), st: stateOf(a), u: usage[a.id], hub: hubOf(a.userId), at: statusOf(a.userId) })),
  );
  const trouble = $derived(rows.filter((r) => r.st.tone !== "ok"));
  const shown = $derived(only === "all" ? rows : trouble);
  const memory = $derived(Object.values(usage).reduce((n, u) => n + (u.memoryMb ?? 0), 0));
  const cpu = $derived(Object.values(usage).reduce((n, u) => n + (u.cpu ?? 0), 0));

  async function mute(ids: number[], on: boolean) {
    try {
      const n = await invoke<number>("launcher_mute", { ids, mute: on });
      notice = n ? `${on ? "Muted" : "Unmuted"} ${n} client${n === 1 ? "" : "s"}` : "That client hasn't started its sound yet. Try again in a moment.";
    } catch (err) {
      notice = String(err);
    }
    await loadMuted();
  }

  async function close(ids: number[]) {
    try {
      await closeClients(ids);
      notice = "Closed";
    } catch (err) {
      notice = String(err);
    }
  }
</script>

<section class="card page-head">
  <div class="icon-tile"><AppWindow size={20} /></div>
  <div class="title">
    <h1>Clients</h1>
    <p aria-live="polite">{notice || (launcher.running.length ? `${launcher.running.length} open, ${(memory / 1024).toFixed(1)} GB memory, ${Math.round(cpu)}% CPU` : "Every client Clo opened shows up here")}</p>
  </div>
  <button class="btn-ghost" disabled={!launcher.running.length} onclick={() => mute(launcher.running, muted.length < launcher.running.length)}>
    {#if launcher.running.length && muted.length >= launcher.running.length}<Volume2 size={14} /> Unmute all{:else}<VolumeX size={14} /> Mute all{/if}
  </button>
  <button class="btn-ghost danger" disabled={!rows.length} onclick={() => close(rows.map((r) => r.a.id))}><X size={14} /> Close all</button>
</section>

<section class="card">
  <div class="seg" {@attach segPill}>
    <button class={{ active: only === "all" }} onclick={() => (only = "all")}>All {rows.length}</button>
    <button class={{ active: only === "trouble" }} onclick={() => (only = "trouble")}>Not in game {trouble.length}</button>
  </div>
  {#if shown.length}
    <table>
      <thead><tr><th>Account</th><th>State</th><th class="n">Memory</th><th class="n">CPU</th><th class="n">FPS</th><th class="n">Open for</th><th></th></tr></thead>
      <tbody>
        {#each shown as { a, quiet, st, u, hub, at } (a.id)}
          <tr>
            <td class="name" style:--mark={markOf(a)}><strong class="secret">{labelOf(a)}</strong><small>{at?.state === "inGame" && at.placeId ? placeName(at.placeId) : ""}</small></td>
            <td class={["state", st.tone]} title={st.text}><i></i>{st.text}</td>
            <td class="n">{u?.memoryMb != null ? `${u.memoryMb} MB` : ""}</td>
            <td class="n">{u?.cpu != null ? `${u.cpu.toFixed(1)}%` : ""}</td>
            <td class="n">{hub?.fps != null ? Math.round(hub.fps) : ""}</td>
            <td class="n">{u ? lasted((now - u.launchedAt) / 1000) : ""}</td>
            <td class="tools">
              {#if u}<button class="btn-ghost icon" aria-label={`${quiet ? "Unmute" : "Mute"} ${labelOf(a)}`} title={quiet ? "Unmute" : "Mute"} onclick={() => mute([a.id], !quiet)}>{#if quiet}<VolumeX size={14} />{:else}<Volume2 size={14} />{/if}</button>{/if}
              <button class="btn-ghost icon" aria-label={`Close ${labelOf(a)}`} title={u ? "Close for good" : "Don't open it"} onclick={() => close([a.id])}><X size={14} /></button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else}
    <p class="none">{rows.length ? "Everything is in game." : "No clients open. Turn on a farm or launch accounts."}</p>
  {/if}
</section>

<style>
  table {
    width: 100%;
    margin-top: 12px;
    border-collapse: collapse;
    font-size: 13px;
  }

  th {
    padding: 8px;
    font-size: 12px;
    font-weight: 500;
    text-align: left;
    color: var(--faint);
  }

  td {
    height: 48px;
    padding: 0 8px;
    border-top: 1px solid var(--line);
  }

  .name {
    padding-left: 12px;
    background: linear-gradient(var(--mark, transparent) 0 0) left / 3px 100% no-repeat;
  }

  .n {
    text-align: right;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  td.n {
    color: var(--muted);
  }

  small {
    display: block;
    font-size: 11px;
    color: var(--faint);
  }

  .state {
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .state i {
    display: inline-block;
    width: 7px;
    height: 7px;
    margin-right: 8px;
    border-radius: 50%;
    background: var(--faint);
  }

  .ok i {
    background: var(--ok);
  }

  .wait i {
    background: var(--warn);
  }

  .bad i {
    background: var(--bad);
  }

  .tools {
    width: 84px;
    text-align: right;
    white-space: nowrap;
  }

  .icon {
    display: inline-flex;
    width: 32px;
    padding: 0;
    justify-content: center;
  }

  .none {
    margin: 0;
    padding: 40px 0;
    text-align: center;
    color: var(--faint);
  }
</style>
