<script module lang="ts">
  let tab = $state("");
  let text = $state("");
</script>

<script lang="ts">
  import { Search } from "@lucide/svelte";
  import { segPill } from "../../ui/segPill";
  import ItemCard from "./ItemCard.svelte";
  import { dashboard, groupsOf, rank, type Group } from "./store.svelte";

  let { userId }: { userId: number } = $props();

  let groups = $state<Group[]>([]);
  let error = $state("");

  $effect(() => {
    void dashboard.changes;
    groupsOf(userId)
      .then((found) => {
        groups = found;
        tab ||= found[0]?.name ?? "";
      })
      .catch((err) => (error = String(err)));
  });

  const shown = $derived.by(() => {
    const wanted = text.trim().toLowerCase();
    return (groups.find((g) => g.name === tab)?.items ?? [])
      .filter((i) => !wanted || `${i.name} ${i.rarity ?? ""} ${i.note ?? ""}`.toLowerCase().includes(wanted))
      .sort((a, b) => rank(a.rarity) - rank(b.rarity) || (b.power ?? 0) - (a.power ?? 0) || b.count - a.count || a.name.localeCompare(b.name));
  });

  const equipped = $derived(tab === "Heroes" ? shown.filter((i) => i.equipped).sort((a, b) => (b.power ?? 0) - (a.power ?? 0)) : shown.filter((i) => i.equipped));
  const rest = $derived(shown.filter((i) => !i.equipped));
  const TITLES: Record<string, [string, string]> = { Heroes: ["Team", "Other heroes"], Gear: ["Equipped", "In the bag"], Pets: ["In use", "Other pets"] };
</script>

<section class="card">
  <div class="bar">
    <div class="seg" {@attach segPill}>
      {#each groups as g (g.name)}
        <button class={{ active: tab === g.name }} onclick={() => (tab = g.name)}>{g.name} {g.items.length}</button>
      {/each}
    </div>
    <label class="search-box"><Search size={14} /><input placeholder="Search" aria-label={`Search ${tab}`} bind:value={text} /></label>
  </div>
  {#if shown.length}
    {#if equipped.length}
      <h2>{TITLES[tab]?.[0] ?? "Equipped"}</h2>
      <ul class={{ cards: true, team: tab === "Heroes" }}>
        {#each equipped as i, n (n)}<ItemCard item={i} group={tab} large={tab === "Heroes"} />{/each}
      </ul>
    {/if}
    {#if rest.length}
      {#if equipped.length}<h2>{TITLES[tab]?.[1] ?? "Other"} <span>{rest.length}</span></h2>{/if}
      <ul class="cards">
        {#each rest as i, n (n)}<ItemCard item={i} group={tab} />{/each}
      </ul>
    {/if}
  {:else}
    <p class="none">{error || (text ? "Nothing matches." : "Nothing here.")}</p>
  {/if}
</section>

<style>
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    justify-content: space-between;
    margin-bottom: 14px;
  }

  .search-box {
    width: 220px;
  }

  h2 {
    margin: 0 0 10px;
    font-size: 13px;
    font-weight: 600;
  }

  h2 span {
    font-weight: 500;
    color: var(--faint);
  }

  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .cards + h2 {
    margin-top: 22px;
  }

  .team {
    grid-template-columns: repeat(auto-fit, minmax(250px, 1fr));
  }

  .none {
    margin: 0;
    padding: 40px 0;
    text-align: center;
    color: var(--faint);
  }
</style>
