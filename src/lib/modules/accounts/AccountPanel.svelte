<script lang="ts">
  import { onMount } from "svelte";
  import { Clock, RotateCcw, SlidersHorizontal, Tag, X } from "@lucide/svelte";
  import Row from "../settings/Row.svelte";
  import Choice from "../settings/Choice.svelte";
  import { setAlias, setOverrides, overrideCount, labelOf, type Account, type Overrides } from "./store.svelte";
  import { ago, history, lasted, lastOnline, placeName, sessionsOf, type Session } from "./history.svelte";

  let { account, onclose }: { account: Account; onclose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let sessions = $state<Session[]>([]);
  let shown = $state(8);
  let notice = $state("");

  onMount(() => dialog.showModal());

  $effect(() => {
    void history.changes;
    sessionsOf(account.userId)
      .then((s) => (sessions = s))
      .catch((err) => (notice = String(err)));
  });

  const own = $derived(account.overrides);
  const custom = $derived(overrideCount(account));
  const best = $derived(account.isMain || account.fullQuality);
  const week = $derived(
    sessions.reduce((sum, s) => sum + Math.max(0, (s.leftAt ?? history.now) - Math.max(s.joinedAt, history.now - 7 * 86400)), 0),
  );

  const fps = [5, 10, 15, 20, 30, 60, 144, 240];
  const cpu = [5, 10, 25, 50];
  const ways = [
    { value: null, label: "Same" },
    { value: true, label: "On" },
    { value: false, label: "Off" },
  ];
  type Way = "lowestGraphics" | "hide3d" | "startTiny" | "mute" | "rejoin";
  const looks: { key: Way; title: string; text: string }[] = [
    { key: "lowestGraphics", title: "Lowest graphics", text: "Applies at the next launch." },
    { key: "hide3d", title: "Hide 3D", text: "Needs CloverBridge." },
    { key: "startTiny", title: "Start tiny", text: "Opens as a tiny window." },
  ];
  const habits: { key: Way; title: string; text: string }[] = [
    { key: "mute", title: "Mute at launch", text: "Turns off its sound as it starts." },
    { key: "rejoin", title: "Auto rejoin", text: "After a kick, crash or freeze." },
  ];

  async function alias(e: Event & { currentTarget: HTMLInputElement }) {
    try {
      await setAlias(account.id, e.currentTarget.value);
      notice = e.currentTarget.value.trim() ? "Alias saved." : "Alias removed.";
    } catch (err) {
      notice = String(err);
    }
  }

  async function set(change: Partial<Overrides>) {
    try {
      await setOverrides([account.id], { ...own, ...change });
      notice = "Saved.";
    } catch (err) {
      notice = String(err);
    }
  }

  const reset = () => set({ fpsCap: null, lowestGraphics: null, hide3d: null, priority: null, cpuLimit: null, startTiny: null, mute: null, rejoin: null });
  const picked = (e: Event & { currentTarget: HTMLSelectElement }) => (e.currentTarget.value === "same" ? null : Number(e.currentTarget.value));
  const when = (at: number) => new Date(at * 1000).toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
</script>

{#snippet choices(list: typeof looks)}
  {#each list as o (o.key)}
    <Row title={o.title} text={o.text}>
      <Choice label={o.title} options={ways} value={own[o.key]} onpick={(v) => set({ [o.key]: v })} />
    </Row>
  {/each}
{/snippet}

<dialog class="modal side" bind:this={dialog} closedby="any" aria-label="Account details" onclose={() => setTimeout(onclose, 200)}>
  <header>
    {#if account.avatarUrl}<img class="secret" src={account.avatarUrl} alt="" />{:else}<div class="face"></div>{/if}
    <div class="who">
      <h2 class="secret">{labelOf(account)}</h2>
      <span class="secret">@{account.name} · {account.userId}</span>
    </div>
    <button class="btn-ghost icon" aria-label="Close" onclick={() => dialog.close()}><X size={15} /></button>
  </header>
  <p class="notice" aria-live="polite">{notice}</p>

  <section>
    <h3><Tag size={13} /> Alias</h3>
    <input class="field" maxlength="32" placeholder={account.name} aria-label="Alias" value={account.alias} onchange={alias} />
    <p class="hint">Shown instead of the username across Clo.</p>
  </section>

  <section>
    <h3><Clock size={13} /> Last online</h3>
    <div class="facts">
      <strong class={{ on: history.last[account.userId]?.online }}>{lastOnline(account.userId)}</strong>
      {#if sessions.length}<span>{lasted(week)} online in the last 7 days</span>{/if}
    </div>
    {#if sessions.length}
      <ol>
        {#each sessions.slice(0, shown) as s (s.id)}
          <li class={{ on: s.leftAt === null }}>
            <div>
              <strong>{placeName(s.placeId)}</strong>
              <span title={s.ended ?? ""}>{s.leftAt === null ? "Playing now" : (s.ended ?? "Closed")}</span>
            </div>
            <div class="time">
              <strong>{when(s.joinedAt)}</strong>
              <span>{[s.leftAt !== s.joinedAt && lasted((s.leftAt ?? history.now) - s.joinedAt), s.leftAt !== null && ago(s.leftAt, history.now)].filter(Boolean).join(" · ")}</span>
            </div>
          </li>
        {/each}
      </ol>
      {#if sessions.length > shown}<button class="btn-ghost" onclick={() => (shown += 20)}>Show older</button>{/if}
    {:else}
      <p class="hint">Sessions show up here once this account joins a game on this PC.</p>
    {/if}
  </section>

  <section class="own">
    <h3>
      <SlidersHorizontal size={13} /> Settings for this account
      {#if custom}<button class="btn-ghost pop" onclick={reset}><RotateCcw size={12} /> Reset {custom}</button>{/if}
    </h3>
    <p class="hint">
      {best
        ? "This account runs at full quality, so only sound and rejoin settings apply to it."
        : "Same follows your main settings. Anything else here wins over them, even in Farm."}
    </p>
    {#if !best}
      <Row title="FPS cap" text="Applies at the next launch, or now with CloverBridge.">
        <select class="field pick" aria-label="FPS cap" value={String(own.fpsCap ?? "same")} onchange={(e) => set({ fpsCap: picked(e) })}>
          <option value="same">Same</option>
          <option value="0">No cap</option>
          {#each fps as n (n)}<option value={String(n)}>{n} FPS</option>{/each}
        </select>
      </Row>
      {@render choices(looks)}
      <Row title="CPU priority" text="Applies now.">
        <select class="field pick" aria-label="CPU priority" value={own.priority ?? "same"} onchange={(e) => set({ priority: e.currentTarget.value === "same" ? null : (e.currentTarget.value as Overrides["priority"]) })}>
          <option value="same">Same</option>
          <option value="normal">Normal</option>
          <option value="belowNormal">Below normal</option>
          <option value="idle">Lowest</option>
        </select>
      </Row>
      <Row title="CPU limit" text="While its window is in the background.">
        <select class="field pick" aria-label="CPU limit" value={String(own.cpuLimit ?? "same")} onchange={(e) => set({ cpuLimit: picked(e) })}>
          <option value="same">Same</option>
          <option value="0">No limit</option>
          {#each cpu as n (n)}<option value={String(n)}>{n}%</option>{/each}
        </select>
      </Row>
    {/if}
    {@render choices(habits)}
  </section>
</dialog>

<style>
  header {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  img,
  .face {
    width: 52px;
    height: 52px;
    border-radius: 16px;
    background: var(--field);
  }

  .who {
    flex: 1;
    min-width: 0;
  }

  h2 {
    margin: 0 0 3px;
    overflow: hidden;
    font-size: 18px;
    letter-spacing: -0.01em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .who span,
  .hint,
  li span,
  .facts span {
    font-size: 12px;
    color: var(--muted);
  }

  .notice {
    min-height: 16px;
    margin: 8px 0 0;
    font-size: 12px;
    color: var(--accent);
  }

  section {
    padding: 14px 0 18px;
    border-top: 1px solid var(--line);
  }

  h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 30px;
    margin: 0 0 8px;
    font-size: 13px;
    font-weight: 600;
  }

  h3 > :global(svg) {
    color: var(--accent);
  }

  h3 button {
    margin-left: auto;
  }

  .hint {
    margin: 8px 0 0;
  }

  .own .hint {
    margin: 0 0 6px;
  }

  .facts {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin-bottom: 10px;
  }

  .facts .on,
  li.on div:first-child span {
    color: var(--accent);
  }

  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    justify-content: space-between;
    gap: 14px;
    padding: 9px 0;
    border-top: 1px solid var(--line);
    font-size: 12px;
  }

  li div {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  li div:first-child > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  li strong {
    font-weight: 500;
  }

  .time {
    flex: none;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .pick {
    width: 132px;
  }

  .icon {
    width: 32px;
    padding: 0;
    justify-content: center;
  }
</style>
