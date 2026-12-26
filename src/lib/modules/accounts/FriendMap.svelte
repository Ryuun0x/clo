<script lang="ts">
  import { friends, keyOf, type Pair } from "./friendRun.svelte";
  import { labelOf, type Account } from "./store.svelte";

  type Props = { groups: { key: string; accounts: Account[] }[]; pairs: Pair[]; done: number; counts: Map<number, { n: number; total: number }> };
  let { groups, pairs, done, counts }: Props = $props();

  const SIZE = 640;
  const MID = SIZE / 2;
  const RING = 206;
  const PULL = 0.22;
  const CROWD = 66;

  let focus = $state<number | null>(null);

  const list = $derived(groups.flatMap((g) => g.accounts));
  const crowded = $derived(pairs.length > CROWD);
  const dot = $derived(Math.min(26, Math.max(11, 400 / Math.max(list.length, 1))));
  const spots = $derived.by(() => {
    const gap = groups.length > 1 ? 1 : 0;
    const slots = list.length + gap * groups.length;
    let slot = 0;
    const found: Record<number, { x: number; y: number; angle: number; left: boolean }> = {};
    for (const g of groups) {
      for (const a of g.accounts) {
        const angle = (slot / slots) * 360 - 90;
        const rad = (angle * Math.PI) / 180;
        found[a.id] = { x: MID + RING * Math.cos(rad), y: MID + RING * Math.sin(rad), angle, left: angle > 90 };
        slot += 1;
      }
      slot += gap;
    }
    return found;
  });
  const busy = $derived(new Set(friends.now?.map((a) => a.id)));

  function curve(a: number, b: number) {
    const [p, q] = [spots[a], spots[b]];
    const bend = (u: number, v: number) => MID + ((u + v) / 2 - MID) * PULL;
    return `M${p.x} ${p.y}Q${bend(p.x, q.x)} ${bend(p.y, q.y)} ${q.x} ${q.y}`;
  }

  const short = (name: string) => (name.length > 14 ? `${name.slice(0, 13)}…` : name);
</script>

<svg viewBox="0 0 {SIZE} {SIZE}" role="img" aria-label="{done} of {pairs.length} pairs are friends">
  {#each pairs as [a, b] (keyOf(a.id, b.id))}
    {const link = $derived(friends.links[keyOf(a.id, b.id)])}
    {const mine = $derived(focus === a.id || focus === b.id)}
    {#if link || mine || !crowded}
      <path d={curve(a.id, b.id)} pathLength={link && link !== "failed" ? 1 : undefined} class={[link ?? "todo", { thin: crowded && !mine, dim: focus !== null && !mine }]} />
    {/if}
  {/each}
  <circle cx={MID} cy={MID} r="54" class="hole" />
  {#if focus !== null && counts.has(focus)}
    <text x={MID} y={MID + 4} class="big">{counts.get(focus)?.n}</text>
    <text x={MID} y={MID + 24} class="sub">of {counts.get(focus)?.total} friends</text>
  {:else}
    <text x={MID} y={MID + 4} class="big">{done}</text>
    <text x={MID} y={MID + 24} class="sub">of {pairs.length} pairs</text>
  {/if}
  {#each list as a (a.id)}
    {const at = $derived(spots[a.id])}
    {const c = $derived(counts.get(a.id) ?? { n: 0, total: 1 })}
    {const on = $derived(busy.has(a.id))}
    <g role="presentation" class={{ dim: focus !== null && focus !== a.id }} onpointerenter={() => (focus = a.id)} onpointerleave={() => (focus = null)}>
      <title>{labelOf(a)}: {c.n} of {c.total}</title>
      <circle cx={at.x} cy={at.y} r={dot + 3} class="base" />
      {#if a.avatarUrl}<image class="secret" href={a.avatarUrl} x={at.x - dot} y={at.y - dot} width={dot * 2} height={dot * 2} style="clip-path: circle(50%)" />{/if}
      <circle cx={at.x} cy={at.y} r={dot + 3} pathLength="1" class={["ring", { busy: on }]} style="stroke-dashoffset: {on ? 0 : 1 - c.n / Math.max(c.total, 1)}" transform="rotate(-90 {at.x} {at.y})" />
      <text class={["name", "secret", { full: c.total > 0 && c.n === c.total, busy: on || focus === a.id, left: at.left }]} transform="translate({at.x} {at.y}) rotate({at.left ? at.angle + 180 : at.angle})" x={at.left ? -dot - 10 : dot + 10} y="4">{short(a.name)}</text>
    </g>
  {/each}
</svg>

<style>
  svg {
    display: block;
    width: 100%;
    max-height: 560px;
  }

  path {
    fill: none;
    stroke-linecap: round;
    transition: opacity 150ms ease;
  }

  .todo {
    stroke: var(--line-strong);
  }

  .failed {
    stroke: var(--warn);
    stroke-dasharray: 5 5;
  }

  .friends,
  .sending,
  .accepting {
    stroke: var(--accent);
    stroke-width: 1.8;
    stroke-dasharray: 1;
    stroke-dashoffset: 0;
    transition:
      stroke-dashoffset 400ms var(--ease-out),
      opacity 150ms ease;
  }

  .friends {
    opacity: 0.7;
  }

  .friends.thin {
    stroke-width: 1;
    opacity: 0.32;
  }

  .sending,
  .accepting {
    stroke: var(--text);
    stroke-width: 3;
  }

  .sending {
    stroke-dashoffset: 0.5;
    animation: draw 400ms var(--ease-out);
  }

  svg path.dim.dim {
    opacity: 0.05;
  }

  g {
    transition: opacity 150ms ease;
  }

  g.dim {
    opacity: 0.5;
  }

  @keyframes draw {
    from {
      stroke-dashoffset: 1;
    }
  }

  .hole {
    fill: var(--card);
    stroke: var(--line);
  }

  .base {
    fill: var(--raised);
    stroke: var(--line-strong);
    stroke-width: 3;
  }

  .ring {
    fill: none;
    stroke: var(--accent);
    stroke-width: 3;
    stroke-dasharray: 1;
    transition: stroke-dashoffset 280ms var(--ease-out);
  }

  .ring.busy {
    stroke: var(--text);
  }

  text {
    fill: var(--text);
    text-anchor: middle;
  }

  .big {
    font-size: 34px;
    font-weight: 700;
  }

  .sub {
    font-size: 12.5px;
    fill: var(--muted);
  }

  .name {
    font-size: 12px;
    text-anchor: start;
    fill: var(--muted);
  }

  .name.left {
    text-anchor: end;
  }

  .name.full {
    fill: var(--ok);
  }

  .name.busy {
    font-weight: 700;
    fill: var(--text);
  }

  @media (prefers-reduced-motion: reduce) {
    path,
    .ring {
      transition: none;
      animation: none;
    }
  }
</style>
