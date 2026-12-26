<script module lang="ts">
  const RANGES = [
    { label: "24 hours", bars: 24, daily: false },
    { label: "7 days", bars: 7, daily: true },
    { label: "30 days", bars: 30, daily: true },
  ];

  let picked = $state("");
  let range = $state.raw(RANGES[0]);
</script>

<script lang="ts">
  import { segPill } from "../../ui/segPill";
  import { history } from "../accounts/history.svelte";
  import { FINDS, brief, type Gain, type Stat } from "./store.svelte";

  let { gains, stats, error }: { gains: Gain[]; stats: Stat[]; error: string } = $props();

  let over = $state<number | null>(null);

  const kinds = $derived([...stats.map((s) => ({ key: s.key, label: s.label })), { key: FINDS, label: "Rare finds" }]);
  const kind = $derived(kinds.find((k) => k.key === picked) ?? kinds[0]);
  const hourNow = $derived(Math.floor(history.now / 3600) * 3600);

  function startOf(back: number) {
    if (!range.daily) return hourNow - back * 3600;
    const day = new Date(hourNow * 1000);
    day.setHours(0, 0, 0, 0);
    day.setDate(day.getDate() - back);
    return day.getTime() / 1000;
  }

  const bars = $derived.by(() => {
    const mine = gains.filter((g) => g.key === kind.key);
    return Array.from({ length: range.bars }, (_, i) => {
      const from = startOf(range.bars - 1 - i);
      const to = i === range.bars - 1 ? Infinity : startOf(range.bars - 2 - i);
      return { from, value: mine.filter((g) => g.hour >= from && g.hour < to).reduce((n, g) => n + g.value, 0) };
    });
  });
  const total = $derived(bars.reduce((n, b) => n + b.value, 0));

  function nice(n: number) {
    const unit = 10 ** Math.floor(Math.log10(Math.max(n, 1)));
    return Math.max(2, [1, 2, 4, 5, 10].map((m) => m * unit).find((m) => m >= n) ?? n);
  }
  const top = $derived(nice(Math.max(...bars.map((b) => b.value))));

  const hour = new Intl.DateTimeFormat("en", { hour: "numeric" });
  const day = new Intl.DateTimeFormat("en", { month: "short", day: "numeric" });
  const named = (from: number) => (range.daily ? day : hour).format(from * 1000);
  const every = $derived(range.bars === 7 ? 1 : range.bars === 24 ? 4 : 5);
</script>

<section class="card">
  <div class="head">
    <div>
      <h2 class="card-title">{kind.key === FINDS ? "Rare finds" : `${kind.label} gained`}</h2>
      <p>{#if error}{error}{:else}<strong>{brief(total)}</strong> in {range.label}{/if}</p>
    </div>
    <div class="picks">
      <div class="seg" {@attach segPill}>
        {#each kinds as k (k.key)}<button class={{ active: k.key === kind.key }} onclick={() => (picked = k.key)}>{k.label}</button>{/each}
      </div>
      <div class="seg" {@attach segPill}>
        {#each RANGES as r (r.label)}<button class={{ active: r === range }} onclick={() => (range = r)}>{r.label}</button>{/each}
      </div>
    </div>
  </div>
  <div class="plot">
    <div class="scale" aria-hidden="true"><span>{brief(top)}</span><span>{brief(top / 2)}</span><span>0</span></div>
    <ul onpointerleave={() => (over = null)}>
      {#each bars as b, i (b.from)}
        <li aria-label="{named(b.from)}: {brief(b.value)}" onpointerenter={() => (over = i)}>
          <i class={{ dim: over !== null && over !== i }} style:height="{(b.value / top) * 100}%"></i>
          {#if over === i}<span class={{ tip: true, left: i > range.bars / 2 }}><strong>{Math.round(b.value).toLocaleString("en")}</strong>{named(b.from)}</span>{/if}
          {#if (range.bars - 1 - i) % every === 0}<small>{named(b.from)}</small>{/if}
        </li>
      {/each}
    </ul>
    {#if !total}<p class="empty">Nothing recorded here yet.</p>{/if}
  </div>
</section>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    align-items: start;
    justify-content: space-between;
  }

  .card-title {
    margin-bottom: 6px;
  }

  p {
    margin: 0;
    color: var(--muted);
  }

  p strong {
    font-size: 20px;
    font-weight: 700;
    color: var(--text);
  }

  .picks {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .picks button {
    padding: 0 12px;
    font-size: 12px;
  }

  .plot {
    position: relative;
    display: grid;
    grid-template-columns: 40px 1fr;
    height: 190px;
    margin-top: 20px;
    padding-bottom: 24px;
  }

  .scale {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    margin: -7px 0;
    font-size: 11px;
    color: var(--faint);
    font-variant-numeric: tabular-nums;
  }

  ul {
    display: flex;
    margin: 0;
    padding: 0;
    border-bottom: 1px solid var(--line-strong);
    background: linear-gradient(var(--line), var(--line)) 0 0 / 100% 1px no-repeat, linear-gradient(var(--line), var(--line)) 0 50% / 100% 1px no-repeat;
    list-style: none;
  }

  li {
    position: relative;
    display: flex;
    flex: 1;
    align-items: end;
    justify-content: center;
  }

  i {
    width: calc(100% - 2px);
    max-width: 26px;
    border-radius: 4px 4px 0 0;
    background: var(--accent);
    transition: opacity 120ms ease;
  }

  .dim {
    opacity: 0.45;
  }

  small {
    position: absolute;
    top: calc(100% + 7px);
    font-size: 11px;
    white-space: nowrap;
    color: var(--faint);
  }

  .tip {
    position: absolute;
    top: 6px;
    left: calc(50% + 18px);
    z-index: 1;
    display: grid;
    gap: 2px;
    padding: 8px 10px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--popover);
    font-size: 11px;
    white-space: nowrap;
    color: var(--muted);
    pointer-events: none;
  }

  .tip.left {
    right: calc(50% + 18px);
    left: auto;
  }

  .tip strong {
    font-size: 13px;
    color: var(--text);
  }

  .empty {
    position: absolute;
    inset: 40% 0 auto 40px;
    text-align: center;
    color: var(--faint);
  }
</style>
