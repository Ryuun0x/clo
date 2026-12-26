<script lang="ts">
  import GameIcon from "./GameIcon.svelte";
  import type { Item } from "./store.svelte";

  let { item, large = false, group }: { item: Item; large?: boolean; group: string } = $props();

  const single = $derived(group === "Gear");
</script>

<li class={{ large }} style:--rarity={item.color ? `#${item.color}` : null}>
  <span class="art"><GameIcon icons={item.icons} size={large ? 84 : 52} /></span>
  <div class="about">
    <div class="line">
      <strong title={item.name}>{item.name}</strong>
      {#if item.count > 1}<b>x{item.count.toLocaleString("en")}</b>{/if}
    </div>
    <small class="sub">
      {#if item.rarity}<span class="rarity">{item.rarity}</span>{/if}
      {#each item.marks as m (m.name)}<span title={m.name}><GameIcon icons={m.icons} size={15} /></span>{/each}
      {#if item.stars}<span class="stars" title={`${item.stars} star${item.stars === 1 ? "" : "s"}`}>{"★".repeat(Math.min(item.stars, 5))}</span>{/if}
    </small>
    {#if item.note}<small>{item.note}</small>{/if}
    {#if item.power}<small class="power">Power <b>{Math.round(item.power).toLocaleString("en")}</b></small>{/if}
  </div>
  {#if item.detail}<small class="detail">{item.detail.replaceAll("  ", ", ")}</small>{/if}
  {#if item.parts.length}
    <div class={{ parts: true, names: large }}>
      {#each item.parts as p, n (n)}
        <span class={{ part: true, empty: !p.icons.length }} title={[p.name, p.note].filter(Boolean).join(", ")} style:--rarity={p.color ? `#${p.color}` : null}>
          <GameIcon icons={p.icons} size={large && !single ? 34 : 24} />
          {#if large || single}
            <span class="what"><span>{single ? `Worn by ${p.name}` : p.name}</span>{#if p.note}<small>{p.note.replaceAll("  ", ", ")}</small>{/if}</span>
          {/if}
        </span>
      {/each}
    </div>
  {/if}
</li>

<style>
  li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 10px 12px;
    align-content: start;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--card-inner);
  }

  .art {
    display: grid;
    align-self: start;
    padding: 4px;
    border: 1px solid color-mix(in srgb, var(--rarity, var(--line-strong)) 55%, transparent);
    border-radius: 9px;
    background: color-mix(in srgb, var(--rarity, transparent) 9%, transparent);
  }

  .about {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 3px;
    align-content: center;
    min-width: 0;
  }

  .line {
    display: flex;
    gap: 8px;
    justify-content: space-between;
  }

  strong {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .large strong {
    font-size: 14px;
    white-space: normal;
  }

  b {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  small {
    font-size: 12px;
    color: var(--muted);
  }

  .sub {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }

  .sub > span {
    display: inline-flex;
  }

  .rarity {
    color: var(--rarity, var(--muted));
  }

  .stars {
    font-size: 11px;
    letter-spacing: 1px;
    color: #ffc42e;
  }

  .power b {
    color: var(--text);
  }

  .detail,
  .parts {
    grid-column: 1 / -1;
  }

  .detail {
    line-height: 1.5;
  }

  .parts {
    display: flex;
    gap: 6px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }

  .names {
    display: grid;
    gap: 8px;
  }

  .part {
    display: flex;
    gap: 10px;
    align-items: center;
    min-width: 0;
  }

  .what {
    display: grid;
    gap: 1px;
    min-width: 0;
    font-size: 12px;
  }

  .what small {
    font-size: 11px;
    line-height: 1.4;
  }

  .empty {
    color: var(--faint);
  }

  .empty > :global(.icon) {
    border: 1px dashed var(--line-strong);
    border-radius: 7px;
  }
</style>
