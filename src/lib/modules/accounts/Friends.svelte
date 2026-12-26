<script lang="ts">
  import { Check, CircleAlert, Globe, Hourglass, Network, RotateCw, Square, Star, UserCheck, UserPlus } from "@lucide/svelte";
  import Avatar from "./Avatar.svelte";
  import FriendMap from "./FriendMap.svelte";
  import Picker from "./Picker.svelte";
  import { accounts, browseAs, labelOf, type Account } from "./store.svelte";
  import { friends, keyOf, members, pairsOf, run, stop } from "./friendRun.svelte";

  const PER_PAIR = 10;

  let clock = $state(Date.now());

  const ready = $derived(accounts.filter((a) => a.cookie === "valid"));
  const groups = $derived(members());
  const list = $derived(groups.flatMap((g) => g.accounts));
  const hub = $derived((list.find((a) => a.id === friends.hub) ?? list.find((a) => a.isMain) ?? list[0])?.id ?? 0);
  const pairs = $derived(pairsOf(list, friends.all, hub));
  const counts = $derived.by(() => {
    const found = new Map(list.map((a) => [a.id, { n: 0, total: 0 }]));
    for (const [a, b] of pairs) {
      const is = friends.links[keyOf(a.id, b.id)] === "friends" ? 1 : 0;
      for (const x of [a, b]) {
        const c = found.get(x.id)!;
        c.n += is;
        c.total += 1;
      }
    }
    return found;
  });
  const done = $derived(pairs.filter(([a, b]) => friends.links[keyOf(a.id, b.id)] === "friends").length);
  const left = $derived(pairs.length - done);
  const minutes = $derived(Math.max(1, Math.round((left * PER_PAIR) / 60)));
  const wait = $derived(friends.waitUntil ? Math.max(0, Math.ceil((friends.waitUntil - clock) / 1000)) : 0);
  const accepting = $derived(friends.now && friends.links[keyOf(friends.now[0].id, friends.now[1].id)] === "accepting");

  $effect(() => {
    if (!friends.waitUntil) return;
    clock = Date.now();
    const tick = setInterval(() => (clock = Date.now()), 1000);
    return () => clearInterval(tick);
  });

  function note(a: Account) {
    if (friends.blocked.includes(a.id)) return { text: "Needs a check", tone: "bad" as const };
    if (friends.out.some((o) => o.id === a.id)) return { text: "Set aside", tone: "bad" as const };
    const c = counts.get(a.id);
    if (!c?.total) return undefined;
    return { text: c.total > 1 ? `${c.n} of ${c.total} friends` : c.n ? "Friends" : "Not yet", tone: c.n === c.total ? ("ok" as const) : undefined };
  }

  async function browse(id: number) {
    try {
      await browseAs(id);
    } catch (err) {
      friends.notice = String(err);
    }
  }

  const long = (m: number) => (m < 60 ? `${m} min` : `${Math.floor(m / 60)} h${m % 60 ? ` ${m % 60} min` : ""}`);
</script>

<section class="card page-head">
  <div class="icon-tile"><UserCheck size={20} /></div>
  <div class="title">
    <h1>Friends</h1>
    <p aria-live="polite" class={{ secret: !!friends.running }}>{friends.notice || "Your accounts add and accept each other"}</p>
  </div>
</section>

{#if pairs.length}
  <section class="card panel" aria-label="Friends progress">
    <header>
      <h2 class="card-title">{friends.running === "add" ? "Adding" : friends.running ? "Checking" : done === pairs.length ? "All friends" : "Pairs"}</h2>
      <span class="count">{done} of {pairs.length}</span>
      <div class="bar"><i style="transform: scaleX({done / pairs.length})"></i></div>
      {#if friends.running}<button class="btn-ghost tall" disabled={friends.stopping} onclick={stop}><Square size={12} /> {friends.stopping ? "Stopping" : "Stop"}</button>{/if}
    </header>

    {#if friends.waitUntil}
      <p class="wait pop" role="status"><Hourglass size={14} /> Roblox asked Clo to slow down. {wait ? `Going on in ${wait} s.` : "Trying again."} Nothing is skipped.</p>
    {/if}

    <div class="cols">
      <div>
        <FriendMap {groups} {pairs} {done} {counts} />
        <div class="legend"><span class="ok">Friends</span><span class="go">Adding now</span><span class="no">Failed</span></div>
      </div>

      <div class="side">
        {#if friends.now}
          <div class="live">
            {#each friends.now as a, i (a.id)}
              {#if i}<span class={["wire", { accepting }]}><UserPlus size={16} /></span>{/if}
              <div class="one"><Avatar src={a.avatarUrl} size={58} /><b class="secret">{a.name}</b>{#if a.alias}<em>{a.alias}</em>{/if}</div>
            {/each}
            <small>{friends.waitUntil ? "Waiting for Roblox" : accepting ? "Accepting the request" : "Sending a request"}</small>
          </div>
        {/if}

        {#if friends.blocked.length}
          <div class="box warn">
            <h3>Needs a check from you</h3>
            <p>Roblox wants a person for these. Open one, add a friend there, then press Add again.</p>
            {#each accounts.filter((a) => friends.blocked.includes(a.id)) as a (a.id)}
              <button class="btn-ghost tall" onclick={() => browse(a.id)}><Globe size={13} /> <span class="secret">{labelOf(a)}</span></button>
            {/each}
          </div>
        {/if}

        {#if friends.out.length}
          <div class="box">
            <h3>Set aside <span>{friends.out.length}</span></h3>
            <ul>
              {#each friends.out as o (o.id)}
                <li class="bad"><CircleAlert size={14} /><span><b class="secret">{o.name}</b><small>{o.text}</small></span></li>
              {/each}
            </ul>
          </div>
        {/if}

        <div class="box">
          <h3>Activity {#if friends.log.length}<span>{friends.log.length}</span>{/if}</h3>
          <ul class="log">
            {#each friends.log as l, i (friends.log.length - i)}
              <li class={{ bad: l.bad }}>
                <span class="duo"><Avatar src={l.a.avatarUrl} size={24} />{#if l.b}<Avatar src={l.b.avatarUrl} size={24} />{/if}</span>
                <span><b class="secret">{l.a.name}{l.b ? ` + ${l.b.name}` : ""}</b>{#if l.bad}<small>{l.text}</small>{/if}</span>
                {#if l.bad}<CircleAlert size={14} />{:else}<Check size={14} />{/if}
              </li>
            {:else}
              <li class="none">{done === pairs.length ? "Everyone is friends." : "New friends show up here."}</li>
            {/each}
          </ul>
        </div>
      </div>
    </div>
  </section>
{/if}

<section class="grid">
  <div class="card col">
    <h2 class="card-title">1 · Who adds who</h2>
    <div class="ways" role="group" aria-label="Who adds who">
      <button class={{ on: friends.all }} aria-pressed={friends.all} disabled={!!friends.running} onclick={() => (friends.all = true)}>
        <Network size={18} /><strong>Everyone</strong><small>All of them with each other</small>
      </button>
      <button class={{ on: !friends.all }} aria-pressed={!friends.all} disabled={!!friends.running} onclick={() => (friends.all = false)}>
        <Star size={18} /><strong>One account</strong><small>All of them with one</small>
      </button>
    </div>
    {#if !friends.all}
      <select class="field secret" aria-label="The account everyone adds" disabled={!!friends.running || !list.length} bind:value={() => hub, (v) => (friends.hub = v)}>
        {#each groups as g (g.key)}
          <optgroup label={g.name}>{#each g.accounts as a (a.id)}<option value={a.id}>{a.name}</option>{/each}</optgroup>
        {:else}
          <option value={0}>Pick accounts first</option>
        {/each}
      </select>
    {/if}
    <p>{!pairs.length ? "Pick two or more accounts." : left ? `${left} pair${left === 1 ? "" : "s"} left, up to about ${long(minutes)}. You can use other pages.` : "Everyone is friends."}</p>
  </div>

  <div class="card col">
    <div class="head">
      <h2 class="card-title">2 · Who joins in</h2>
      <button class="btn-ghost tall" disabled={!!friends.running || !pairs.length} onclick={() => run("check", pairs)}><RotateCw size={13} /> Check</button>
      <button class="btn-light" disabled={!!friends.running || !left} onclick={() => run("add", pairs)}>
        <UserPlus size={14} /> {friends.running ? "Working" : left ? `Add ${left} pair${left === 1 ? "" : "s"}` : pairs.length ? "All friends" : "Pick accounts"}
      </button>
    </div>
    <Picker list={ready} bind:picked={friends.picked} disabled={!!friends.running} {note} />
  </div>
</section>

<style>
  .panel,
  .col,
  .side {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }

  header,
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .head {
    gap: 6px;
    min-height: 36px;
  }

  .head h2 {
    flex: 1;
  }

  h2,
  h3,
  p {
    margin: 0;
  }

  h3 {
    display: flex;
    justify-content: space-between;
    font-size: 12.5px;
    font-weight: 600;
  }

  h3 span,
  .count {
    font-size: 12px;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }

  p {
    font-size: 12px;
    line-height: 1.5;
    color: var(--faint);
  }

  .page-head p {
    font-size: 13px;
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

  .wait {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
    border: 1px solid color-mix(in srgb, var(--warn) 35%, transparent);
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--warn) 9%, transparent);
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
    color: var(--warn);
  }

  .cols {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 320px;
    gap: 18px;
    align-items: start;
  }

  .legend {
    display: flex;
    justify-content: center;
    gap: 18px;
    font-size: 11.5px;
    color: var(--muted);
  }

  .legend span::before {
    display: inline-block;
    width: 14px;
    height: 3px;
    margin-right: 7px;
    border-radius: 3px;
    background: var(--accent);
    vertical-align: middle;
    content: "";
  }

  .legend .go::before {
    background: var(--text);
  }

  .legend .no::before {
    background: var(--warn);
  }

  .live {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 54px minmax(0, 1fr);
    justify-items: center;
    align-items: start;
    gap: 8px 4px;
    padding: 18px 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: radial-gradient(60% 70% at 50% 35%, var(--accent-soft), transparent 75%), var(--card-inner);
  }

  .live > small {
    grid-column: 1 / -1;
  }

  .one {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 5px;
    width: 100%;
    font-size: 12.5px;
  }

  .one b {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  em {
    padding: 2px 7px;
    border-radius: 6px;
    background: rgba(220, 255, 236, 0.07);
    font-size: 10.5px;
    font-style: normal;
    color: var(--muted);
  }

  .wire {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    margin-top: 12px;
    border: 1px solid var(--line-strong);
    border-radius: 50%;
    color: var(--muted);
    transition:
      background-color 200ms ease,
      color 200ms ease;
  }

  .wire.accepting {
    border-color: transparent;
    background: var(--accent);
    color: var(--on-accent);
  }

  .box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--card-inner);
  }

  .box.warn {
    border-color: color-mix(in srgb, var(--warn) 35%, transparent);
  }

  small {
    font-size: 11px;
    color: var(--faint);
  }

  ul {
    max-height: 150px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .log {
    max-height: 260px;
  }

  li {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 5px 0;
    color: var(--ok);
  }

  li.bad {
    color: var(--warn);
  }

  li.none {
    font-size: 12px;
    color: var(--faint);
  }

  li > span:not(.duo) {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  li b {
    overflow: hidden;
    font-size: 12px;
    font-weight: 550;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--text);
  }

  li > :global(svg) {
    flex: none;
  }

  .duo {
    display: flex;
    flex: none;
  }

  .duo > :global(* + *) {
    margin-left: -8px;
    box-shadow: 0 0 0 2px var(--card-inner);
  }

  .grid {
    display: grid;
    grid-template-columns: 360px minmax(0, 1fr);
    gap: 16px;
    align-items: start;
  }

  .ways {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }

  .ways button {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    padding: 13px;
    border: 1px solid var(--line);
    border-radius: 11px;
    background: var(--card-inner);
    color: var(--text);
    text-align: left;
    cursor: pointer;
    transition:
      border-color 150ms ease,
      background-color 150ms ease;
  }

  .ways button :global(svg) {
    margin-bottom: 6px;
    color: var(--muted);
  }

  .ways strong {
    font-size: 13px;
  }

  .ways button.on {
    border-color: var(--accent-line);
    background: var(--accent-soft);
  }

  .ways button.on :global(svg) {
    color: var(--accent);
  }

  .ways button:disabled {
    cursor: default;
    opacity: 0.6;
  }

  @media (max-width: 1080px) {
    .grid {
      grid-template-columns: 300px minmax(0, 1fr);
    }

    .cols {
      grid-template-columns: minmax(0, 1fr) 280px;
    }
  }
</style>
