<script module lang="ts">
  type Server = { id: string; maxPlayers: number; playing: number; fps: number | null; ping: number | null };
  type Mode = "picked" | "best" | "spread";
  let servers = $state<Server[]>([]);
  let cursor = $state<string | null>(null);
  let loadedFor = $state<number | null>(null);
  let mostFirst = $state(true);
  let chosen = $state<string | null>(null);
  let mode = $state<Mode>("best");
  let picked = $state(new Set<number>());
</script>

<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { Server as ServerIcon, RefreshCw, Rocket } from "@lucide/svelte";
  import GamePicker from "../launcher/GamePicker.svelte";
  import { target, launcher, describe, type LaunchSummary } from "../launcher/store.svelte";
  import { accounts, labelOf } from "../accounts/store.svelte";
  import { segPill } from "../../ui/segPill";

  type Page = { servers: Server[]; nextPageCursor: string | null };

  let loading = $state(false);
  let notice = $state("");

  const place = $derived.by(() => {
    const n = Number(target.placeId.trim());
    return Number.isInteger(n) && n > 0 ? n : null;
  });
  const ready = $derived(accounts.filter((a) => a.cookie === "valid" && !launcher.running.includes(a.id)));
  const free = (s: Server) => Math.max(0, s.maxPlayers - s.playing);
  const byPing = $derived([...servers].sort((a, b) => (a.ping ?? 9999) - (b.ping ?? 9999)));

  async function load(more = false) {
    if (!place) return;
    loading = true;
    notice = "";
    try {
      const page = await invoke<Page>("servers_list", { placeId: place, cursor: more ? cursor : null, mostFirst });
      const seen = new Set(more ? servers.map((s) => s.id) : []);
      servers = [...(more ? servers : []), ...page.servers.filter((s) => !seen.has(s.id))];
      cursor = page.nextPageCursor;
      loadedFor = place;
      if (!more) chosen = null;
      if (!servers.length) notice = "No public servers with free slots right now.";
    } catch (err) {
      notice = String(err);
    } finally {
      loading = false;
    }
  }

  function toggle(id: number) {
    const next = new Set(picked);
    if (!next.delete(id)) next.add(id);
    picked = next;
  }

  const plan = $derived.by((): { pairs: [number, string][]; error: string | null } => {
    const ids = ready.filter((a) => picked.has(a.id)).map((a) => a.id);
    const n = ids.length;
    if (!n) return { pairs: [], error: "Pick accounts to send." };
    if (!servers.length || loadedFor !== place) return { pairs: [], error: "Load servers first." };
    if (mode === "picked") {
      const s = servers.find((x) => x.id === chosen);
      if (!s) return { pairs: [], error: "Click a server in the list." };
      if (free(s) < n) return { pairs: [], error: `That server has room for ${free(s)}, not ${n}.` };
      return { pairs: ids.map((id) => [id, s.id]), error: null };
    }
    if (mode === "best") {
      const s = byPing.find((x) => free(x) >= n);
      if (!s) return { pairs: [], error: `No loaded server has room for ${n}. Load more, or spread them out.` };
      return { pairs: ids.map((id) => [id, s.id]), error: null };
    }
    const open = byPing.filter((x) => free(x) > 0);
    if (open.length < n) return { pairs: [], error: `Only ${open.length} loaded servers have room. Load more.` };
    return { pairs: ids.map((id, i) => [id, open[i].id]), error: null };
  });

  const targets = $derived(new Set(plan.pairs.map(([, job]) => job)));

  async function send() {
    if (!place || plan.error) return;
    launcher.busy = true;
    notice = "";
    try {
      const r = await invoke<LaunchSummary>("launcher_launch_servers", { placeId: place, plan: plan.pairs });
      notice = describe(r) + ".";
    } catch (err) {
      notice = String(err);
    } finally {
      launcher.busy = false;
    }
  }
</script>

<section class="card page-head">
  <div class="icon-tile"><ServerIcon size={20} /></div>
  <div class="title">
    <h1>Servers</h1>
    <p aria-live="polite">{notice || "Pick a game's server and send accounts into it"}</p>
  </div>
</section>

<section class="grid">
  <div class="card">
    <h2 class="card-title">Game</h2>
    <GamePicker />
    <div class="bar">
      <div class="seg" {@attach segPill}>
        <button class={{ active: mostFirst }} onclick={() => ((mostFirst = true), load())}>Most players</button>
        <button class={{ active: !mostFirst }} onclick={() => ((mostFirst = false), load())}>Fewest players</button>
      </div>
      <button class="btn-light" disabled={!place || loading} onclick={() => load()}>
        <RefreshCw size={14} class={loading ? "spin" : ""} />
        {servers.length && loadedFor === place ? "Refresh" : "Load servers"}
      </button>
    </div>

    {#if servers.length && loadedFor === place}
      <div class="table" role="listbox" aria-label="Servers">
        <div class="head"><span>Players</span><span>Ping</span><span>FPS</span><span>Server</span></div>
        {#each servers as s (s.id)}
          <button
            role="option"
            aria-selected={chosen === s.id}
            class={["row", { chosen: chosen === s.id, target: targets.has(s.id) }]}
            onclick={() => ((chosen = s.id), (mode = "picked"))}
          >
            <span class="players">
              <i style="--fill: {s.maxPlayers ? s.playing / s.maxPlayers : 0}"></i>
              {s.playing}/{s.maxPlayers}
            </span>
            <span>{s.ping ?? "—"}{s.ping != null ? " ms" : ""}</span>
            <span>{s.fps != null ? Math.round(s.fps) : "—"}</span>
            <span class="id">{s.id.slice(0, 8)}</span>
          </button>
        {/each}
      </div>
      {#if cursor}
        <button class="btn-ghost more" disabled={loading} onclick={() => load(true)}>Load more</button>
      {/if}
    {:else}
      <p class="hint">{place ? "Load the servers for this game." : "Search for a game or enter a Place ID."}</p>
    {/if}
  </div>

  <div class="card side">
    <div class="list-head">
      <h2 class="card-title">Accounts</h2>
      <div class="tools">
        <button class="btn-ghost" onclick={() => (picked = new Set(ready.map((a) => a.id)))}>All</button>
        <button class="btn-ghost" onclick={() => (picked = new Set())}>Clear</button>
      </div>
    </div>
    {#if ready.length === 0}
      <p class="hint">Valid accounts that aren't in a game show up here.</p>
    {:else}
      <ul>
        {#each ready as a (a.id)}
          <li>
            <label>
              <input type="checkbox" checked={picked.has(a.id)} onchange={() => toggle(a.id)} />
              <span class="secret">{labelOf(a)}</span>
            </label>
          </li>
        {/each}
      </ul>
    {/if}

    <h2 class="card-title where">Where they go</h2>
    <div class="seg modes" {@attach segPill}>
      <button class={{ active: mode === "best" }} onclick={() => (mode = "best")}>Together</button>
      <button class={{ active: mode === "spread" }} onclick={() => (mode = "spread")}>Spread out</button>
      <button class={{ active: mode === "picked" }} onclick={() => (mode = "picked")}>Picked</button>
    </div>
    <p class="hint">
      {mode === "best"
        ? "All in one server with room for everyone, lowest ping first."
        : mode === "spread"
          ? "Each account in a different server, lowest ping first."
          : "All in the server you clicked."}
    </p>
    <button class="btn-light go" disabled={!!plan.error || launcher.busy} onclick={send}>
      <Rocket size={14} />
      {launcher.busy ? "Launching..." : plan.error ?? `Send ${plan.pairs.length} account${plan.pairs.length === 1 ? "" : "s"}`}
    </button>
  </div>
</section>

<style>
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 280px;
    gap: 12px;
    align-items: start;
    padding-bottom: 40px;
  }

  @media (max-width: 900px) {
    .grid {
      grid-template-columns: 1fr;
    }
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 8px;
    margin: 14px 0 10px;
  }

  .table {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 52vh;
    overflow-y: auto;
  }

  .head,
  .row {
    display: grid;
    grid-template-columns: 1.4fr 0.8fr 0.6fr 1fr;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    font-size: 12px;
  }

  .head {
    position: sticky;
    top: 0;
    background: var(--card);
    color: var(--faint);
    font-size: 11px;
  }

  .row {
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--muted);
    text-align: left;
    transition:
      background-color 150ms ease,
      border-color 150ms ease;
  }

  .row.target {
    background: var(--accent-soft);
    color: var(--text);
  }

  .row.chosen {
    border-color: var(--accent-line);
    color: var(--text);
  }

  @media (hover: hover) and (pointer: fine) {
    .row:hover:not(.target) {
      background: rgba(255, 255, 255, 0.04);
    }
  }

  .players {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text);
  }

  .players i {
    position: relative;
    width: 54px;
    height: 5px;
    border-radius: 3px;
    background: var(--field);
    overflow: hidden;
  }

  .players i::after {
    content: "";
    position: absolute;
    inset: 0;
    background: var(--accent);
    transform-origin: left;
    transform: scaleX(var(--fill));
  }

  .id {
    font-family: ui-monospace, monospace;
    color: var(--faint);
  }

  .more {
    margin-top: 8px;
  }

  .hint {
    margin: 10px 0 0;
    font-size: 12px;
    color: var(--muted);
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
    max-height: 30vh;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  label {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 4px;
    font-size: 12px;
  }

  .where {
    margin-top: 18px;
  }

  .modes {
    display: flex;
  }

  .modes button {
    flex: 1;
    padding: 0 6px;
    font-size: 12px;
    white-space: nowrap;
  }

  .go {
    width: 100%;
    justify-content: center;
    margin-top: 14px;
  }

  :global(.spin) {
    animation: spin 800ms linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
