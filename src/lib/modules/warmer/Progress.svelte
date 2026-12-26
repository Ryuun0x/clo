<script lang="ts">
  import { Check, CircleAlert, Hourglass, Shirt, Square, User } from "@lucide/svelte";
  import Avatar from "../accounts/Avatar.svelte";
  import ItemTile from "./ItemTile.svelte";
  import { stopDressing, warm, type Row, type Step } from "./warmRun.svelte";

  const ALL: { key: Step; label: string }[] = [
    { key: "items", label: "Items" },
    { key: "body", label: "Body and colors" },
    { key: "wear", label: "Putting it on" },
    { key: "gifts", label: "Gifts" },
  ];
  const ORDER: Step[] = ["items", "body", "wear", "gifts", "done"];
  const TAGS = { owned: "Owned", missing: "Not owned", free: "Got free", gift: "Gift" };

  let clock = $state(Date.now());

  const now = $derived(warm.rows.find((r) => r.state === "now"));
  const finished = $derived(warm.rows.filter((r) => r.state === "done" || r.state === "failed"));
  const row = $derived(warm.rows.find((r) => r.id === warm.shown) ?? now ?? finished.at(-1) ?? warm.rows[0]);
  const STEPS = $derived(warm.gifts ? ALL : ALL.slice(0, 3));
  const left = $derived(warm.waitUntil ? Math.max(0, Math.ceil((warm.waitUntil - clock) / 1000)) : 0);
  const at = $derived(row ? ORDER.indexOf(row.step) : 0);

  const says = (r: Row) =>
    r.state === "waiting" ? "Waiting" : r.state === "now" ? (warm.waitUntil ? "Waiting for Roblox" : "Dressing now") : r.state === "done" ? !r.worn ? "Dressed earlier" : `Wearing ${r.worn}${r.gotFree + r.gifts ? `, ${r.gotFree + r.gifts} new` : ""}` : r.state === "stopped" ? "Stopped" : r.worn ? "Dressed, no gifts" : "Failed";

  $effect(() => {
    if (!warm.waitUntil) return;
    clock = Date.now();
    const tick = setInterval(() => (clock = Date.now()), 1000);
    return () => clearInterval(tick);
  });
</script>

{#if row}
  <section class="card panel" aria-label="Dressing progress">
    <header>
      <h2 class="card-title">{warm.running ? "Dressing" : "Last run"}</h2>
      <span class="count" aria-live="polite">{finished.length} of {warm.rows.length}</span>
      <div class="bar"><i style="transform: scaleX({finished.length / warm.rows.length})"></i></div>
      {#if warm.running}
        <button class="btn-ghost" disabled={warm.stopping} onclick={stopDressing}><Square size={12} /> {warm.stopping ? "Stopping" : "Stop"}</button>
      {/if}
    </header>

    {#if warm.waitUntil}
      <p class="wait pop" role="status"><Hourglass size={14} /> Roblox asked Clo to slow down. {left ? `Going on in ${left} s.` : "Trying again."} Nothing is skipped.</p>
    {/if}

    <div class="cols">
      <div class="stage">
        {#key row.after ?? row.before}
          {#if row.after ?? row.before}
            <img class="figure secret pop" src={row.after ?? row.before} alt="" />
          {:else}
            <span class="figure blank"><User size={40} /></span>
          {/if}
        {/key}
        <strong class="secret">{row.name}</strong>
        {#if row.alias}<em>{row.alias}</em>{/if}
        <small class={{ bad: row.state === "failed" }}>{says(row)}</small>
        {#if row.state === "done" && row.before}
          <small>{row.after ? "New look" : "Before. The new picture takes a moment"}</small>
        {/if}
      </div>

      <div class="work">
        <ol>
          {#each STEPS as s, i (s.key)}
            <li class={{ done: at > i, now: at === i && row.state === "now", bad: at === i && row.state === "failed" }}>
              <span class="dot">{#if at > i}<Check size={11} />{:else}{i + 1}{/if}</span>{s.label}
            </li>
          {/each}
        </ol>
        {#if row.error}<p class="error"><CircleAlert size={14} /> {row.error}</p>{/if}
        <ul class="items">
          {#each row.items as item (item.id)}
            <ItemTile id={item.id} name={item.name} tag={TAGS[item.state]} tone={item.state === "missing" ? "dim" : item.state === "owned" ? "" : "new"} />
          {:else}
            <li class="none">{row.state === "waiting" ? "Its items show up here when it's this account's turn." : row.state === "now" ? "Looking at its items" : "No items."}</li>
          {/each}
        </ul>
      </div>

      <ul class="queue">
        {#each warm.rows as r (r.id)}
          <li>
            <button class={[r.state, { active: r.id === row.id }]} aria-pressed={r.id === row.id} title={says(r)} onclick={() => (warm.shown = r.state === "now" ? null : r.id)}>
              <span class="mug"><Avatar src={r.avatarUrl} size={28} />{#if r.state === "done"}<i><Check size={9} strokeWidth={4} /></i>{/if}</span>
              <span class="who"><b class="secret">{r.name}</b><small>{says(r)}</small></span>
              {#if r.state === "failed"}<CircleAlert size={14} />{:else if r.state === "now"}<Shirt size={14} />{/if}
              {#if r.alias}<em>{r.alias}</em>{/if}
            </button>
          </li>
        {/each}
      </ul>
    </div>
  </section>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  header {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .card-title {
    margin: 0;
  }

  .count {
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }

  .bar {
    flex: 1;
    height: 5px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--field);
  }

  .bar i {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--accent);
    transform-origin: left;
    transition: transform 300ms var(--ease-out);
  }

  .cols {
    display: grid;
    grid-template-columns: 190px minmax(0, 1fr) 260px;
    gap: 16px;
    align-items: start;
  }

  .stage {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: radial-gradient(75% 50% at 50% 42%, var(--accent-soft), transparent 75%), var(--card-inner);
    text-align: center;
  }

  .figure {
    width: 164px;
    height: 190px;
    object-fit: contain;
  }

  .blank {
    display: grid;
    place-items: center;
    color: var(--faint);
  }

  small {
    font-size: 11px;
    color: var(--faint);
  }

  small.bad,
  .error {
    color: var(--bad);
  }

  .work {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  ol,
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  ol {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 18px;
  }

  ol li {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--faint);
    transition: color 200ms ease;
  }

  .dot {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border: 1px solid var(--line-strong);
    border-radius: 50%;
    font-size: 10px;
    transition:
      background-color 200ms ease,
      border-color 200ms ease;
  }

  ol .now {
    color: var(--text);
  }

  ol .now .dot {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  ol .done {
    color: var(--muted);
  }

  ol .done .dot {
    border-color: transparent;
    background: var(--accent);
    color: var(--on-accent);
  }

  ol .bad .dot {
    border-color: var(--bad);
  }

  .error {
    display: flex;
    align-items: center;
    gap: 7px;
    margin: 0;
    font-size: 12px;
  }

  .items {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(92px, 1fr));
    gap: 8px;
    max-height: 250px;
    overflow-y: auto;
  }

  .none {
    grid-column: 1 / -1;
    padding: 22px;
    border: 1px dashed var(--line);
    border-radius: 11px;
    text-align: center;
    font-size: 12px;
    color: var(--faint);
  }

  .queue {
    max-height: 290px;
    overflow-y: auto;
  }

  .queue button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 7px 9px;
    border: 1px solid transparent;
    border-radius: 10px;
    background: none;
    text-align: left;
    color: var(--muted);
    cursor: pointer;
  }

  .queue button.active {
    border-color: var(--line-strong);
    background: rgba(220, 255, 236, 0.05);
    color: var(--text);
  }

  .queue .waiting,
  .queue .stopped {
    opacity: 0.55;
  }

  .queue button > :global(svg) {
    flex: none;
    color: var(--accent);
  }

  .queue .failed > :global(svg),
  .queue .failed small {
    color: var(--bad);
  }

  .mug {
    position: relative;
    display: flex;
    flex: none;
  }

  .mug i {
    position: absolute;
    right: -3px;
    bottom: -3px;
    display: grid;
    place-items: center;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
  }

  .who {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .who b,
  .who small {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .who b {
    font-size: 12.5px;
    font-weight: 600;
  }

  em {
    flex: none;
    padding: 2px 7px;
    border-radius: 6px;
    background: rgba(220, 255, 236, 0.07);
    font-size: 10.5px;
    font-style: normal;
    color: var(--muted);
  }

  .wait {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    padding: 10px 12px;
    border: 1px solid color-mix(in srgb, var(--warn) 35%, transparent);
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--warn) 9%, transparent);
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
    color: var(--warn);
  }

  @media (hover: hover) and (pointer: fine) {
    .queue button:hover {
      background: rgba(220, 255, 236, 0.04);
    }
  }

  @media (max-width: 1080px) {
    .cols {
      grid-template-columns: 170px minmax(0, 1fr);
    }

    .queue {
      grid-column: 1 / -1;
      max-height: 170px;
    }
  }
</style>
