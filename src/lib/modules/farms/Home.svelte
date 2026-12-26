<script lang="ts">
  import { privacy } from "../../ui/privacy.svelte";
  import { Plus, LayoutGrid, Maximize2, Minimize2, Pencil, Play, Sprout, X } from "@lucide/svelte";
  import { goto } from "$app/navigation";
  import { accounts, labelOf, labelOfUser, type Account } from "../accounts/store.svelte";
  import { ago, history, lasted, placeName } from "../accounts/history.svelte";
  import { arrangeWindows, cancelLaunches, launcher, showWindows } from "../launcher/store.svelte";
  import { retrying } from "../relauncher/store.svelte";
  import { stateOf } from "../watcher/state";
  import Toggle from "../settings/Toggle.svelte";
  import FarmEditor from "./FarmEditor.svelte";
  import { clock, farms, loadHealth, resumeAccounts, saveFarms, seatsOf, type Farm } from "./store.svelte";

  let notice = $state("");
  let editing = $state<Farm | null>(null);

  $effect(() => {
    void history.changes;
    loadHealth().catch((err) => (notice = String(err)));
  });

  const byId = $derived(new Map(accounts.map((a) => [a.id, a])));
  const views = $derived(
    farms.list.map((farm) => {
      const live = farms.active.includes(farm.id);
      const people = farm.accounts.map((id) => byId.get(id)).filter((a): a is Account => !!a);
      const states = new Map(people.map((a) => [a.id, stateOf(a, live)]));
      const health = people.map((a) => farms.health[a.userId]).filter((h) => !!h);
      return {
        farm,
        live,
        states,
        total: people.length,
        up: people.filter((a) => states.get(a.id)?.tone === "ok").length,
        paused: people.filter((a) => farms.paused.includes(a.id) && !launcher.running.includes(a.id)).map((a) => a.id),
        drops: health.reduce((n, h) => n + h.drops, 0),
        average: people.length ? health.reduce((n, h) => n + h.inGameSecs, 0) / people.length : 0,
        seats: seatsOf(farm).map((s) => ({ ...s, people: s.ids.map((id) => byId.get(id)).filter((a): a is Account => !!a).map((a) => ({ a, st: states.get(a.id)! })) })),
      };
    }),
  );

  const wanted = $derived(views.filter((v) => v.live).reduce((n, v) => n + v.total, 0));
  const up = $derived(views.filter((v) => v.live).reduce((n, v) => n + v.up, 0));
  const headline = $derived(
    wanted ? (up === wanted ? `All ${wanted} accounts in game` : `${up} of ${wanted} in game`) : launcher.running.length ? `${launcher.running.length} running, no farm on` : "Nothing is farming",
  );
  const summary = $derived(
    wanted ? "Clo reopens anything that drops." : farms.list.length ? "Turn on a farm and Clo keeps its accounts in game." : "Make a farm and Clo keeps its accounts in game for you.",
  );

  const recent = $derived(farms.drops.filter((d) => d.at > history.now - 86_400));
  const reasons = $derived(
    Object.entries(recent.reduce<Record<string, number>>((all, d) => ({ ...all, [d.reason]: (all[d.reason] ?? 0) + 1 }), {}))
      .sort((a, b) => b[1] - a[1])
      .slice(0, 4),
  );

  const fresh = (): Farm => ({ id: Date.now(), name: "", accounts: [], placeId: null, servers: [], perServer: null, on: true, hours: null });

  async function act(work: Promise<unknown>, done = "") {
    try {
      const r = await work;
      notice = done || (typeof r === "string" ? r : "");
    } catch (err) {
      notice = String(err);
    }
  }

  const turn = (farm: Farm, on: boolean) =>
    act(saveFarms(farms.list.map((f) => (f.id === farm.id ? { ...f, on } : f))), on ? `${farm.name} is on` : `${farm.name} is off, closing its clients`);
</script>

<header class="top">
  <div>
    <h1>{headline}</h1>
    <p aria-live="polite">{notice || summary}</p>
  </div>
  <button class="btn-ghost tall" disabled={launcher.running.length === 0} onclick={() => act(showWindows(false))}><Minimize2 size={14} /> Minimize all</button>
  <button class="btn-ghost tall" disabled={launcher.running.length === 0} onclick={() => act(showWindows(true))}><Maximize2 size={14} /> Restore all</button>
  <button class="btn-ghost tall" disabled={launcher.running.length === 0} onclick={() => act(arrangeWindows())}><LayoutGrid size={14} /> Arrange windows</button>
  <button class="btn-light" disabled={accounts.length === 0} onclick={() => (editing = fresh())}><Plus size={14} /> New farm</button>
</header>

{#if launcher.waiting.length || retrying()}
  <section class="queue pop" role="status">
    <span><strong>{launcher.waiting.length}</strong> in line to launch, <strong>{retrying()}</strong> waiting to retry</span>
    <button class="btn-ghost danger" onclick={() => act(cancelLaunches(), "Cancelled. Press Resume on a farm to start its accounts again.")}><X size={13} /> Cancel all</button>
  </section>
{/if}

<section class="stagger farms">
  {#each views as { farm, live, total, up, paused, drops, average, seats }, i (farm.id)}
    <article class={["card farm", { live }]} style="--i: {i}">
      <div class="line">
        <h2>{farm.name}</h2>
        <strong class="count">{up}<small>/{total}</small></strong>
        <button class="btn-ghost icon" aria-label={`Edit ${farm.name}`} title="Edit this farm" onclick={() => (editing = farm)}><Pencil size={14} /></button>
        <Toggle label={`Keep ${farm.name} running`} checked={farm.on} onchange={(on) => turn(farm, on)} />
      </div>
      <p class="facts">
        <span>{farm.placeId ? placeName(farm.placeId) : `${farm.servers.length} server${farm.servers.length === 1 ? "" : "s"}`}</span>
        <span>{farm.hours ? `${clock(farm.hours.from)} to ${clock(farm.hours.to)}${farm.on && !live ? ", waiting" : ""}` : "All day"}</span>
        <span>{lasted(average)} in game each, last 24 h</span>
        <span>{drops} drop{drops === 1 ? "" : "s"}</span>
      </p>
      <div class="servers">
        {#each seats as s, n (n)}
          <div class="server">
            {#if s.server}<span class="tag">{s.server.startsWith("@") ? s.server : `Server ${n + 1}`}</span>{/if}
            <div class="seats">
              {#each s.people as { a, st } (a.id)}
                <button class={["seat", st.tone]} title={privacy.on ? st.text : `${labelOf(a)}: ${st.text}`} aria-label={`${labelOf(a)}: ${st.text}`} onclick={() => goto(`/accounts?open=${a.id}`)}>
                  {#if a.avatarUrl}<img class="secret" src={a.avatarUrl} alt="" />{:else}<span class="secret">{a.name.slice(-3)}</span>{/if}
                  <i></i>
                </button>
              {/each}
            </div>
          </div>
        {/each}
      </div>
      {#if live && paused.length}
        <div class="paused">
          <span>{paused.length} paused because you closed or cancelled {paused.length === 1 ? "it" : "them"}</span>
          <button class="btn-ghost" onclick={() => act(resumeAccounts(paused), "Resumed")}><Play size={13} /> Resume</button>
        </div>
      {/if}
    </article>
  {:else}
    <div class="card none">
      <Sprout size={24} />
      <strong>No farms yet</strong>
      <p>Pick the accounts, paste your private server links, and choose the hours. Clo opens every account, spreads them over the servers and brings back any that drop.</p>
      <button class="btn-light" disabled={accounts.length === 0} onclick={() => (editing = fresh())}><Plus size={14} /> Make the first farm</button>
    </div>
  {/each}
</section>

<section class="card">
  <h2 class="card-title">Why accounts dropped, last 24 hours</h2>
  {#if recent.length}
    <div class="reasons">
      {#each reasons as [reason, n] (reason)}<span><strong>{n}</strong>{reason}</span>{/each}
    </div>
    <ul>
      {#each recent.slice(0, 8) as d (d.id)}
        <li><span class="secret name">{labelOfUser(d.userId)}</span><span class="why">{d.reason}</span><time>{ago(d.at, history.now)}</time></li>
      {/each}
    </ul>
  {:else}
    <p class="calm">No drops recorded.</p>
  {/if}
</section>

{#if editing}{#key editing.id}<FarmEditor farm={editing} onclose={() => (editing = null)} />{/key}{/if}

<style>
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 18px 2px 6px;
  }

  .top > div {
    flex: 1;
  }

  h1 {
    margin: 0 0 6px;
    font-size: 30px;
    font-weight: 700;
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
  }

  p {
    margin: 0;
    color: var(--muted);
  }

  .tall {
    height: 36px;
    padding: 0 14px;
    border-radius: var(--radius-sm);
    font-size: 13px;
  }

  .queue,
  .paused {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
    border: 1px solid rgba(245, 176, 65, 0.3);
    border-radius: var(--radius-sm);
    background: rgba(245, 176, 65, 0.08);
    font-size: 13px;
  }

  .paused {
    margin-top: 14px;
    border-color: var(--line);
    background: var(--card-inner);
    color: var(--muted);
  }

  .farms {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(420px, 1fr));
    gap: 16px;
    align-items: start;
  }

  .farm.live {
    border-color: var(--accent-line);
  }

  .line {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  h2 {
    margin: 0;
  }

  .card-title {
    margin-bottom: 14px;
  }

  .farm h2 {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: 17px;
    font-weight: 650;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    font-size: 22px;
    font-variant-numeric: tabular-nums;
  }

  .count small {
    font-size: 14px;
    font-weight: 500;
    color: var(--faint);
  }

  .icon {
    width: 32px;
    padding: 0;
    justify-content: center;
  }

  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 16px;
    margin: 6px 0 16px;
    font-size: 12px;
  }

  .servers {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .server {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--card-inner);
  }

  .tag {
    flex: none;
    width: 72px;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 12px;
    color: var(--faint);
  }

  .seats {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .seat {
    position: relative;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 2px solid var(--tone);
    border-radius: 12px;
    background: var(--field);
    color: var(--muted);
    font-size: 11px;
    cursor: pointer;
    transition:
      transform 160ms var(--ease-out),
      border-color 200ms ease;
  }

  .seat:active {
    transform: scale(var(--press));
  }

  .seat img {
    width: 100%;
    height: 100%;
    border-radius: 9px;
    transition: opacity 200ms ease;
  }

  .seat i {
    position: absolute;
    right: -4px;
    bottom: -4px;
    width: 11px;
    height: 11px;
    border: 2px solid var(--card-inner);
    border-radius: 50%;
    background: var(--tone);
  }

  .ok {
    --tone: var(--ok);
  }

  .wait {
    --tone: var(--warn);
  }

  .bad {
    --tone: var(--bad);
  }

  .off {
    --tone: var(--line-strong);
  }

  .off img,
  .wait img,
  .bad img {
    opacity: 0.45;
  }

  .none {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 48px 24px;
    color: var(--faint);
    text-align: center;
  }

  .none strong {
    font-size: 16px;
    color: var(--text);
  }

  .none p {
    max-width: 52ch;
    margin-bottom: 8px;
    line-height: 1.5;
  }

  .reasons {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 12px;
  }

  .reasons span {
    display: flex;
    gap: 8px;
    max-width: 100%;
    padding: 6px 12px;
    border-radius: 8px;
    background: var(--card-inner);
    font-size: 12px;
    color: var(--muted);
  }

  .reasons strong {
    color: var(--text);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: 150px minmax(0, 1fr) auto;
    gap: 14px;
    padding: 9px 0;
    border-top: 1px solid var(--line);
    font-size: 13px;
  }

  .name,
  .why {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .why {
    color: var(--muted);
  }

  time,
  .calm {
    font-size: 12px;
    color: var(--faint);
  }
</style>
