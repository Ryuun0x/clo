<script module lang="ts">
  let chosen = $state("");
</script>

<script lang="ts">
  import { ChartNoAxesColumn } from "@lucide/svelte";
  import { segPill } from "../../ui/segPill";
  import { labelOfUser } from "../accounts/store.svelte";
  import { ago, history } from "../accounts/history.svelte";
  import { hubOf } from "../bridge/store.svelte";
  import AccountGame from "./AccountGame.svelte";
  import Inventory from "./Inventory.svelte";
  import Overview from "./Overview.svelte";
  import Pulls from "./Pulls.svelte";
  import { dashboard, watchDashboard, type GameState, type Row, type View } from "./store.svelte";

  const VIEWS: { value: View; label: string }[] = [
    { value: "overview", label: "Overview" },
    { value: "inventory", label: "Inventory" },
    { value: "history", label: "History" },
  ];

  let notice = $state("");

  $effect(() => watchDashboard((err) => (notice = String(err))));

  const titles = $derived([...new Set(dashboard.states.map((s) => s.title))].sort());
  const title = $derived(titles.includes(chosen) ? chosen : (titles[0] ?? ""));

  function problems(s: GameState, live: boolean) {
    const list = s.stats.filter((x) => x.max !== null && x.value >= x.max * 0.9).map((x) => `${x.label} ${x.value}/${x.max}`);
    if (live) list.push(...s.stats.filter((x) => x.time && x.value <= history.now).map((x) => `${x.label} ready`));
    return list;
  }

  const rows = $derived<Row[]>(
    dashboard.states
      .filter((s) => s.title === title)
      .map((state) => {
        const hub = hubOf(state.userId);
        const live = !!hub && !hub.stalled;
        return { state, live, name: labelOfUser(state.userId), stats: new Map(state.stats.map((x) => [x.key, x])), problems: problems(state, live) };
      })
      .sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true })),
  );
  const live = $derived(rows.filter((r) => r.live));
  const away = $derived(rows.filter((r) => !r.live));
  const picked = $derived(rows.find((r) => r.state.userId === dashboard.user) ?? null);
  const about = $derived(picked ? `${title}, ${picked.live ? "live" : `last seen ${ago(picked.state.at, history.now)}`}` : `${title}, ${live.length} of ${rows.length} accounts live`);
</script>

<section class="card page-head">
  <div class="icon-tile"><ChartNoAxesColumn size={20} /></div>
  <div class="title">
    <h1>Dashboard</h1>
    <p aria-live="polite">{notice || (rows.length ? about : "What your accounts have in game")}</p>
  </div>
  {#if rows.length}
    <select
      class="field who secret"
      aria-label="Account"
      value={String(picked?.state.userId ?? "")}
      onchange={(e) => (dashboard.user = Number(e.currentTarget.value) || null)}
    >
      <option value="">All accounts</option>
      {#if live.length}
        <optgroup label="Live">{#each live as r (r.state.userId)}<option value={String(r.state.userId)}>{r.name}</option>{/each}</optgroup>
      {/if}
      {#if away.length}
        <optgroup label="Not connected">{#each away as r (r.state.userId)}<option value={String(r.state.userId)}>{r.name}</option>{/each}</optgroup>
      {/if}
    </select>
  {/if}
</section>

{#if rows.length}
  <div class="views">
    <div class="seg" {@attach segPill}>
      {#each VIEWS as v (v.value)}<button class={{ active: dashboard.view === v.value }} onclick={() => (dashboard.view = v.value)}>{v.label}</button>{/each}
    </div>
    {#if titles.length > 1}
      <select class="field" aria-label="Game" value={title} onchange={(e) => (chosen = e.currentTarget.value)}>
        {#each titles as t (t)}<option value={t}>{t}</option>{/each}
      </select>
    {/if}
  </div>
  {#key picked?.state.userId}
    {#if dashboard.view === "overview"}
      <Overview {rows} {picked} {title} />
    {:else if dashboard.view === "inventory"}
      {#if picked}<AccountGame userId={picked.state.userId} />{:else}<Inventory {title} />{/if}
    {:else}
      <section class="card"><Pulls userId={picked?.state.userId ?? null} /></section>
    {/if}
  {/key}
{:else if dashboard.loaded}
  <section class="card none">
    <strong>No account has reported yet</strong>
    <p>Put CloverBridge.lua in your executor's autoexec folder, then open an account. It shows here within a minute of joining a supported game.</p>
  </section>
{/if}

<style>
  .who {
    width: 240px;
    height: 38px;
    font-size: 13px;
    font-weight: 500;
  }

  .views {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  optgroup {
    font-size: 11px;
    font-weight: 500;
    color: var(--faint);
  }

  .none {
    margin: 0;
    padding: 48px 20px;
    text-align: center;
    color: var(--faint);
  }

  .none strong {
    color: var(--text);
  }

  .none p {
    max-width: 440px;
    margin: 8px auto 0;
  }
</style>
