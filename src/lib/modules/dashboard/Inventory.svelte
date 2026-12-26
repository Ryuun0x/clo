<script module lang="ts">
  let tab = $state("");
  let text = $state("");
  let rarity = $state("");
</script>

<script lang="ts">
  import { Search, X } from "@lucide/svelte";
  import { segPill } from "../../ui/segPill";
  import { labelOfUser } from "../accounts/store.svelte";
  import GameIcon from "./GameIcon.svelte";
  import { RARITIES, brief, dashboard, inventoryOf, rank, type HeldGroup, type Owner } from "./store.svelte";

  let { title }: { title: string } = $props();

  const PAGE = 60;

  let groups = $state<HeldGroup[]>([]);
  let shown = $state(PAGE);
  let error = $state("");
  let open = $state<string | null>(null);
  let dialog = $state<HTMLDialogElement>();

  $effect(() => {
    void dashboard.changes;
    inventoryOf(title)
      .then((list) => {
        groups = list;
        error = "";
      })
      .catch((err) => (error = String(err)));
  });

  const sum = (owners: Owner[]) => owners.reduce((n, o) => n + o.count, 0);
  const users = (owners: Owner[]) => new Set(owners.map((o) => o.userId)).size;
  const words = $derived(text.trim().toLowerCase().split(/\s+/).filter(Boolean));

  const found = $derived(
    groups.map((g) => ({
      name: g.name,
      items: g.items
        .filter((i) => !rarity || i.rarity === rarity)
        .map((i) => {
          const about = `${i.name} ${i.rarity ?? ""}`.toLowerCase();
          const owners = i.owners.filter((o) => words.every((w) => `${about} ${(o.note ?? "").toLowerCase()}`.includes(w)));
          return { ...i, owners, key: `${i.name}|${i.rarity}`, count: sum(owners) };
        })
        .filter((i) => i.owners.length)
        .sort((a, b) => rank(a.rarity) - rank(b.rarity) || b.count - a.count || a.name.localeCompare(b.name)),
    })),
  );
  const current = $derived(found.find((g) => g.name === tab) ?? found[0]);
  const item = $derived(current?.items.find((i) => i.key === open));
  const rarities = $derived(RARITIES.filter((r) => groups.find((g) => g.name === current?.name)?.items.some((i) => i.rarity === r)));
  const holders = $derived((item?.owners ?? []).toSorted((a, b) => b.count - a.count || labelOfUser(a.userId).localeCompare(labelOfUser(b.userId), undefined, { numeric: true })));

  function pick(name: string) {
    tab = name;
    rarity = "";
    shown = PAGE;
  }

  function show(key: string) {
    open = key;
    dialog?.showModal();
  }

  function visit(userId: number) {
    dialog?.close();
    dashboard.user = userId;
  }
</script>

<section class="card">
  <div class="bar">
    <div class="seg" {@attach segPill}>
      {#each found as g (g.name)}<button class={{ active: g.name === current?.name }} onclick={() => pick(g.name)}>{g.name} {brief(g.items.reduce((n, i) => n + i.count, 0))}</button>{/each}
    </div>
    <div class="right">
      {#if rarities.length > 1}
        <select class="field" aria-label="Rarity" bind:value={rarity}>
          <option value="">Every rarity</option>
          {#each rarities as r (r)}<option value={r}>{r}</option>{/each}
        </select>
      {/if}
      <label class="search-box">
        <Search size={14} />
        <input placeholder="Search, for example cannon +10" aria-label="Search every account" bind:value={text} />
        {#if text}<button aria-label="Clear" onclick={() => (text = "")}><X size={13} /></button>{/if}
      </label>
    </div>
  </div>
  {#if current?.items.length}
    <ul>
      {#each current.items.slice(0, shown) as i (i.key)}
        <li style:--rarity={i.color ? `#${i.color}` : null}>
          <button onclick={() => show(i.key)}>
            <span class="art"><GameIcon icons={i.icons} size={48} /></span>
            <span class="about">
              <strong title={i.name}>{i.name}</strong>
              {#if i.rarity}<small class="rarity">{i.rarity}</small>{/if}
              <small>{users(i.owners)} account{users(i.owners) === 1 ? "" : "s"}</small>
            </span>
            <b>{brief(i.count)}</b>
          </button>
        </li>
      {/each}
    </ul>
    {#if current.items.length > shown}<button class="btn-ghost more" onclick={() => (shown += PAGE)}>Show more</button>{/if}
  {:else}
    <p class="none">{error || (text || rarity ? "Nothing matches." : "Nothing here yet.")}</p>
  {/if}
</section>

<dialog class="modal side" bind:this={dialog} closedby="any" aria-label="Who has it" onclose={() => (open = null)}>
  {#if item}
    <header style:--rarity={item.color ? `#${item.color}` : null}>
      <span class="art"><GameIcon icons={item.icons} size={64} /></span>
      <div>
        <h2>{item.name}</h2>
        <p>{#if item.rarity}<span class="rarity">{item.rarity}</span>, {/if}{item.count.toLocaleString("en")} on {users(item.owners)} account{users(item.owners) === 1 ? "" : "s"}</p>
      </div>
      <button class="btn-ghost close" aria-label="Close" onclick={() => dialog?.close()}><X size={15} /></button>
    </header>
    <ul class="owners">
      {#each holders as o, n (n)}
        <li>
          <button onclick={() => visit(o.userId)}>
            <span class="secret">{labelOfUser(o.userId)}</span>
            <small>{[o.equipped ? "In use" : null, o.note].filter(Boolean).join(", ")}</small>
            <b>{o.count.toLocaleString("en")}</b>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</dialog>

<style>
  .bar,
  .right {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }

  .right select {
    width: 150px;
  }

  .bar {
    align-items: start;
    justify-content: space-between;
    margin-bottom: 16px;
  }

  .search-box {
    width: 260px;
  }

  .search-box button {
    display: grid;
    padding: 2px;
    border: 0;
    background: none;
    color: var(--faint);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li button {
    display: flex;
    gap: 12px;
    align-items: center;
    width: 100%;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--card-inner);
    text-align: left;
    transition: border-color 150ms ease, background-color 150ms ease;
  }

  .art {
    display: grid;
    flex: none;
    padding: 4px;
    border: 1px solid color-mix(in srgb, var(--rarity, var(--line-strong)) 55%, transparent);
    border-radius: 9px;
    background: color-mix(in srgb, var(--rarity, transparent) 9%, transparent);
  }

  .about {
    display: grid;
    flex: 1;
    gap: 2px;
    min-width: 0;
  }

  .about strong {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  small {
    font-size: 12px;
    color: var(--muted);
  }

  .rarity {
    color: var(--rarity, var(--muted));
  }

  b {
    font-size: 15px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .more {
    display: flex;
    margin: 16px auto 0;
  }

  .none {
    margin: 0;
    padding: 48px 0;
    text-align: center;
    color: var(--faint);
  }

  header {
    display: flex;
    gap: 16px;
    align-items: center;
    margin-bottom: 20px;
  }

  h2 {
    margin: 0 0 4px;
    font-size: 17px;
  }

  header p {
    margin: 0;
    color: var(--muted);
  }

  .close {
    align-self: start;
    width: 32px;
    height: 32px;
    margin-left: auto;
    padding: 0;
    justify-content: center;
  }

  .owners {
    grid-template-columns: 1fr;
    gap: 6px;
  }

  .owners span {
    font-weight: 500;
  }

  .owners small {
    flex: 1;
    text-align: right;
  }

  @media (hover: hover) and (pointer: fine) {
    li button:hover {
      border-color: var(--line-strong);
      background: var(--raised);
    }
  }
</style>
