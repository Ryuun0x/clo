<script lang="ts">
  import { TriangleAlert, Users, Sparkles } from "@lucide/svelte";
  import Count from "../../ui/Count.svelte";
  import { history } from "../accounts/history.svelte";
  import Gains from "./Gains.svelte";
  import GameIcon from "./GameIcon.svelte";
  import Pulls from "./Pulls.svelte";
  import { FINDS, brief, dashboard, gainsOf, type Gain, type Row, type Stat } from "./store.svelte";

  let { rows, picked, title }: { rows: Row[]; picked: Row | null; title: string } = $props();

  const HOURS = 24;
  const TOP = 8;

  let gains = $state<Gain[]>([]);
  let error = $state("");

  $effect(() => {
    void dashboard.changes;
    gainsOf(title, picked?.state.userId ?? null)
      .then((list) => {
        gains = list;
        error = "";
      })
      .catch((err) => (error = String(err)));
  });

  const scope = $derived(picked ? [picked] : rows);
  const earning = $derived((picked ?? rows[0]).state.stats.filter((s) => s.earns));
  const main = $derived(earning[0]);
  const thisHour = $derived(Math.floor(history.now / 3600) * 3600);
  const gained = (key: string, days: number) => gains.filter((g) => g.key === key && g.hour > thisHour - days * HOURS * 3600).reduce((n, g) => n + g.value, 0);
  const tiles = $derived(
    earning.slice(0, 2).map((s) => ({
      ...s,
      sum: scope.reduce((n, r) => n + (r.stats.get(s.key)?.value ?? 0), 0),
      day: gained(s.key, 1),
      hour: scope.reduce((n, r) => n + (r.live ? (r.state.earned[s.key]?.perHour ?? 0) : 0), 0),
    })),
  );
  const power = $derived(picked?.stats.get("power"));
  const rest = $derived(picked ? picked.state.stats.filter((s) => s !== power && !s.earns) : []);

  const best = $derived(
    main
      ? rows
          .map((r) => ({ ...r, day: r.state.earned[main.key]?.day ?? 0 }))
          .filter((r) => r.day > 0)
          .sort((a, b) => b.day - a.day)
          .slice(0, TOP)
      : [],
  );
  const look = $derived(scope.filter((r) => r.problems.length));

  function figure(s: Stat) {
    if (!s.time) return s.max ? `${brief(s.value)} / ${brief(s.max)}` : brief(s.value);
    const mins = Math.ceil((s.value - history.now) / 60);
    return mins <= 0 ? "Ready" : mins < 60 ? `In ${mins} min` : `In ${Math.round(mins / 60)} h`;
  }
</script>

<section class="tiles">
  {#each tiles as t (t.key)}
    <div class="card tile">
      <span class="label">{t.label}</span>
      <span class="tile-icon"><GameIcon icons={t.icons} size={36} /></span>
      <strong><Count value={t.sum} format={brief} /></strong>
      <small>+{brief(t.day)} in 24 hours{t.hour ? `, +${brief(t.hour)} an hour` : ""}</small>
    </div>
  {/each}
  <div class="card tile">
    <span class="label">Rare finds in 24 hours</span>
    <span class="tile-icon lucide"><Sparkles size={22} /></span>
    <strong><Count value={gained(FINDS, 1)} /></strong>
    <small>{brief(gained(FINDS, 7))} in 7 days, Mythic and up</small>
  </div>
  {#if picked && power}
    <div class="card tile">
      <span class="label">{power.label}</span>
      <span class="tile-icon"><GameIcon icons={power.icons} size={36} /></span>
      <strong><Count value={power.value} /></strong>
      <small>{picked.live ? "Live" : "Not connected"}</small>
    </div>
  {:else}
    <div class="card tile">
      <span class="label">Accounts live</span>
      <span class="tile-icon lucide"><Users size={22} /></span>
      <strong>{rows.filter((r) => r.live).length}<em>/{rows.length}</em></strong>
      <small>{look.length ? `${look.length} need${look.length === 1 ? "s" : ""} a look` : "All fine"}</small>
    </div>
  {/if}
</section>

{#if rest.length}
  <section class="card facts">
    {#each rest as s (s.key)}
      <div>
        <GameIcon icons={s.icons} size={26} />
        <span><small>{s.label}</small><strong class={{ full: s.max !== null && s.value >= s.max * 0.9 }}>{figure(s)}</strong></span>
      </div>
    {/each}
  </section>
{/if}

<Gains {gains} stats={earning} {error} />

<div class={{ pair: true, one: !!picked }}>
  <section class="card">
    <div class="line">
      <h2 class="card-title">Latest rare finds</h2>
      <button class="link" onclick={() => (dashboard.view = "history")}>See all</button>
    </div>
    <Pulls userId={picked?.state.userId ?? null} few />
  </section>
  {#if !picked}
    <section class="card">
      <h2 class="card-title">Top accounts, {main?.label.toLowerCase()} in 24 hours</h2>
      <ul>
        {#each best as r (r.state.userId)}
          <li>
            <button onclick={() => (dashboard.user = r.state.userId)}>
              <span class="secret name">{r.name}</span>
              <span class="track"><i style:width="{(r.day / best[0].day) * 100}%"></i></span>
              <b>+{brief(r.day)}</b>
            </button>
          </li>
        {:else}
          <li class="none">Nothing earned yet.</li>
        {/each}
      </ul>
    </section>
  {/if}
</div>

{#if look.length && !picked}
  <section class="card">
    <h2 class="card-title warn"><TriangleAlert size={14} /> Needs a look</h2>
    <div class="look">
      {#each look as r (r.state.userId)}
        <button onclick={() => (dashboard.user = r.state.userId)}><strong class="secret">{r.name}</strong><small>{r.problems.join(", ")}</small></button>
      {/each}
    </div>
  </section>
{/if}

<style>
  .tile small {
    display: block;
    margin-top: 6px;
    color: var(--faint);
  }

  .tile .tile-icon {
    top: 18px;
    opacity: 1;
  }

  .tile .lucide {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 10px;
    background: var(--accent-soft);
  }

  em {
    font-size: 15px;
    font-style: normal;
    font-weight: 500;
    color: var(--faint);
  }

  .facts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 16px;
    padding-block: 16px;
  }

  .facts div {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .facts span {
    display: grid;
    gap: 2px;
  }

  .facts small {
    color: var(--muted);
  }

  .facts strong {
    font-size: 15px;
    font-variant-numeric: tabular-nums;
  }

  .facts .full {
    color: var(--warn);
  }

  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
    align-items: start;
  }

  .pair.one {
    grid-template-columns: 1fr;
  }

  .line {
    display: flex;
    justify-content: space-between;
  }

  .link {
    align-self: start;
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 12px;
  }

  ul {
    display: grid;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li button {
    display: grid;
    grid-template-columns: 130px 1fr 64px;
    gap: 12px;
    align-items: center;
    width: 100%;
    height: 36px;
    padding: 0 8px;
    border: 0;
    border-radius: 8px;
    background: none;
    text-align: left;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .track i {
    display: block;
    height: 8px;
    min-width: 4px;
    border-radius: 0 4px 4px 0;
    background: var(--accent);
  }

  li b {
    font-weight: 500;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .none {
    padding: 40px 0;
    text-align: center;
    color: var(--faint);
  }

  .warn {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .warn :global(svg) {
    color: var(--warn);
  }

  .look {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
    gap: 8px;
  }

  .look button {
    display: grid;
    gap: 3px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--card-inner);
    text-align: left;
  }

  .look strong {
    font-weight: 500;
  }

  .look small {
    color: var(--warn);
  }

  @media (hover: hover) and (pointer: fine) {
    li button:hover,
    .look button:hover {
      background: var(--raised);
    }
  }
</style>
