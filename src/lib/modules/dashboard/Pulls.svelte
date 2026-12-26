<script module lang="ts">
  let lowest = $state("Mythic");
</script>

<script lang="ts">
  import { labelOfUser } from "../accounts/store.svelte";
  import { ago, history } from "../accounts/history.svelte";
  import GameIcon from "./GameIcon.svelte";
  import { RARITIES, atLeast, dashboard, pullsOf, type Pull } from "./store.svelte";

  let { userId, few = false }: { userId: number | null; few?: boolean } = $props();

  const FEW = 6;
  const SOURCES: Record<string, string> = { Heroes: "Summoned", Gear: "Gear", Pets: "Pet" };

  let list = $state<Pull[]>([]);
  let loaded = $state(false);
  let error = $state("");

  $effect(() => {
    void dashboard.changes;
    const wanted = few ? "Mythic" : lowest;
    pullsOf(userId, wanted ? atLeast(wanted) : [])
      .then((found) => {
        if (!few && wanted !== lowest) return;
        list = few ? found.slice(0, FEW) : found;
        loaded = true;
        error = "";
      })
      .catch((err) => (error = String(err)));
  });

  const date = new Intl.DateTimeFormat("en", { weekday: "long", month: "long", day: "numeric" });
  const time = new Intl.DateTimeFormat("en", { hour: "numeric", minute: "2-digit" });

  function dayOf(at: number) {
    const name = date.format(at * 1000);
    if (name === date.format(history.now * 1000)) return "Today";
    return name === date.format((history.now - 86_400) * 1000) ? "Yesterday" : name;
  }

  const days = $derived(few ? [{ name: "", list }] : [...Map.groupBy(list, (p) => dayOf(p.at))].map(([name, list]) => ({ name, list })));
</script>

{#if !few}
  <div class="bar">
    <h2 class="card-title">Finds and summons</h2>
    <select class="field pick" aria-label="Rarity" bind:value={lowest}>
      {#each RARITIES.slice(0, 5) as r (r)}<option value={r}>{r === "Divine" ? r : `${r} and up`}</option>{/each}
      <option value="">Every rarity</option>
    </select>
  </div>
{/if}
{#if error}
  <p class="none">{error}</p>
{:else if list.length}
  {#each days as d (d.name)}
    {#if d.name}<h3>{d.name} <span>{d.list.reduce((n, p) => n + p.count, 0)}</span></h3>{/if}
    <ul>
      {#each d.list as p (p.id)}
        <li style:--rarity={p.color ? `#${p.color}` : null}>
          <span class="frame"><GameIcon icons={p.icons} size={36} /></span>
          <span class="what">
            <span><strong>{p.name}</strong>{#if p.count > 1}&nbsp;x{p.count}{/if}{#if p.isNew}<b>New</b>{/if}</span>
            <small><span class="rarity">{p.rarity ?? ""}</span>{SOURCES[p.source] ?? p.source}</small>
          </span>
          <span class="when">
            {#if userId === null}<span class="secret">{labelOfUser(p.userId)}</span>{/if}
            <time>{few ? ago(p.at, history.now) : time.format(p.at * 1000)}</time>
          </span>
        </li>
      {/each}
    </ul>
  {/each}
{:else if loaded}
  <p class="none">Nothing rare yet. New heroes, gear and pets show here as your accounts get them.</p>
{/if}

<style>
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .bar h2 {
    margin: 0;
  }

  .pick {
    width: 170px;
  }

  h3 {
    margin: 20px 0 4px;
    font-size: 12px;
    font-weight: 500;
    color: var(--muted);
  }

  h3 span {
    margin-left: 4px;
    color: var(--faint);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 56px;
    border-top: 1px solid var(--line);
  }

  li:first-child {
    border-top: 0;
  }

  .frame {
    display: grid;
    flex: none;
    padding: 2px;
    border: 1px solid color-mix(in srgb, var(--rarity, var(--line-strong)) 60%, transparent);
    border-radius: 8px;
    background: color-mix(in srgb, var(--rarity, transparent) 9%, transparent);
  }

  .what {
    display: grid;
    flex: 1;
    gap: 2px;
    min-width: 0;
  }

  strong {
    font-weight: 500;
  }

  small,
  time {
    font-size: 12px;
    color: var(--faint);
  }

  .rarity {
    margin-right: 8px;
    color: var(--rarity, var(--muted));
  }

  b {
    margin-left: 8px;
    padding: 2px 6px;
    border-radius: 6px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 11px;
    font-weight: 500;
  }

  .when {
    display: grid;
    gap: 2px;
    text-align: right;
    color: var(--muted);
  }

  .none {
    margin: 0;
    padding: 40px 0;
    text-align: center;
    color: var(--faint);
  }
</style>
