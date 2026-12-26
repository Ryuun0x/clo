<script module lang="ts">
  let picked = $state<number[]>([]);
  let stopping = $state(false);
</script>

<script lang="ts">
  import { onDestroy } from "svelte";
  import { Dices, ListChecks, Play, Square, X } from "@lucide/svelte";
  import { accounts, type Account } from "../accounts/store.svelte";
  import { elsewhere, onlineNow } from "../accounts/history.svelte";
  import { farms } from "../farms/store.svelte";
  import Picker from "../accounts/Picker.svelte";
  import GamePicker from "../launcher/GamePicker.svelte";
  import { launcher } from "../launcher/store.svelte";
  import type { Game } from "../launcher/games.svelte";
  import { segPill } from "../../ui/segPill";
  import Num from "../settings/Num.svelte";
  import { statusOf } from "../watcher/store.svelte";
  import { loadMix, mix, plan, play, startPlay, stopPlay, watchPlay } from "./playRun.svelte";

  let error = $state("");
  let starting = $state(false);

  const unlisten = watchPlay();
  onDestroy(() => unlisten.then((u) => u()));

  const ready = $derived(accounts.filter((a) => a.cookie === "valid"));
  const farming = $derived(new Set(farms.list.filter((f) => f.on).flatMap((f) => f.accounts)));
  const chosen = $derived(ready.filter((a) => picked.includes(a.id) && !taken(a)).map((a) => a.id));
  const kinds = $derived([...Map.groupBy(mix.games, (g) => g.genre)].sort(([, a], [, b]) => b.length - a.length));
  const rounds = $derived(Math.ceil(chosen.length / plan.atOnce) * plan.gamesEach * plan.minutes);

  $effect(() => {
    if (plan.random) loadMix();
  });

  function taken(a: Account) {
    if (farming.has(a.id)) return "Its farm is on";
    if (launcher.running.includes(a.id) || launcher.waiting.includes(a.id) || statusOf(a.userId)?.state === "inGame") return "Open here";
    return elsewhere(a.userId) ? "Online on another device" : "";
  }

  function saying(a: Account) {
    const row = play.rows[a.id];
    if (!row) return "";
    const game = [...plan.games, ...mix.games].find((g: { placeId: number }) => g.placeId === row.placeId)?.name ?? "a game";
    if (row.state === "waiting") return "Waiting for its turn";
    if (row.state === "joining") return `Joining ${game}`;
    if (row.state === "playing" && row.until) return `In ${game} until ${new Date(row.until).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}`;
    if (row.state === "failed") return row.text ?? "Failed";
    return `${row.state === "done" ? "Done" : "Stopped"}, played ${row.played}`;
  }

  function note(a: Account) {
    const text = saying(a);
    const state = play.rows[a.id]?.state;
    return text ? { text, tone: state === "failed" ? ("bad" as const) : state === "playing" ? ("ok" as const) : undefined } : undefined;
  }

  function add(game: Game) {
    if (!plan.games.some((g: { placeId: number }) => g.placeId === game.placeId)) plan.games.push({ placeId: game.placeId, name: game.name, icon: game.icon });
  }

  async function start() {
    error = "";
    stopping = false;
    starting = true;
    try {
      const online = await onlineNow();
      const free = accounts.filter((a) => chosen.includes(a.id) && !online.has(a.userId)).map((a) => a.id);
      if (free.length) await startPlay(free);
      else error = "They are all online already";
    } catch (err) {
      error = String(err);
    } finally {
      starting = false;
    }
  }

  async function stop() {
    stopping = true;
    await stopPlay();
  }

  const long = (m: number) => (m < 60 ? `${m} min` : `${Math.floor(m / 60)} h${m % 60 ? ` ${m % 60} min` : ""}`);
</script>

<section class="grid">
  <div class="card col">
    <div class="head">
      <h2 class="card-title">1 · Games</h2>
      <div class="seg small" role="group" aria-label="Which games" {@attach segPill}>
        <button class={{ active: !plan.random }} disabled={play.running} aria-pressed={!plan.random} onclick={() => (plan.random = false)}><ListChecks size={13} /> My games</button>
        <button class={{ active: plan.random }} disabled={play.running} aria-pressed={plan.random} onclick={() => (plan.random = true)}><Dices size={13} /> Random</button>
      </div>
    </div>
    {#if plan.random}
      {#if kinds.length}
        <ul class="kinds">
          {#each kinds as [genre, games] (genre)}
            <li class="pop" title={games.map((g) => g.name).join("\n")}>
              <span class="art">{#each games.slice(0, 3) as g (g.placeId)}{#if g.icon}<img src={g.icon} alt="" />{/if}{/each}</span>
              <strong>{genre}</strong>
              <small>{games.length} game{games.length === 1 ? "" : "s"}</small>
            </li>
          {/each}
        </ul>
        <p class="hint">Every account joins different popular games, a new type each time.</p>
      {:else}
        <p class={["hint", { bad: mix.error }]}>{mix.error || "Loading popular games"}</p>
        {#if mix.error}<button class="btn-ghost" onclick={loadMix}>Try again</button>{/if}
      {/if}
    {:else if plan.games.length}
      <ul class="chosen">
        {#each plan.games as g, i (g.placeId)}
          <li>
            {#if g.icon}<img src={g.icon} alt="" />{:else}<span class="noicon"></span>{/if}
            <strong>{g.name}</strong>
            <button aria-label="Remove {g.name}" disabled={play.running} onclick={() => plan.games.splice(i, 1)}><X size={14} /></button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="hint">Add a few games. Each account gets its own random order.</p>
    {/if}
    {#if !plan.random && !play.running && plan.games.length < 20}<GamePicker onpick={add} />{/if}
  </div>

  <div class="card col">
    <h2 class="card-title">2 · Who plays</h2>
    {#if play.running}
      <Picker list={ready} picked={ready.filter((a) => play.rows[a.id]).map((a) => a.id)} disabled {note} />
    {:else}
      <Picker list={ready} bind:picked blocked={taken} {note} />
    {/if}
    <div class="set"><span>Time in each game</span><div><Num label="Minutes in each game" value={plan.minutes} min={1} max={600} step={5} unit="min" onchange={(v) => (plan.minutes = Math.min(600, Math.max(1, v ?? 20)))} /></div></div>
    <div class="set"><span>Games per account</span><div><Num label="Games per account" value={plan.gamesEach} min={1} max={20} onchange={(v) => (plan.gamesEach = Math.min(20, Math.max(1, v ?? 2)))} /></div></div>
    <div class="set"><span>Accounts at once</span><div><Num label="Accounts at once" value={plan.atOnce} min={1} max={30} onchange={(v) => (plan.atOnce = Math.min(30, Math.max(1, v ?? 3)))} /></div></div>
    <div class="foot">
      <p class={["hint", { bad: error }]} aria-live="polite">{error || (chosen.length && !play.running ? `About ${long(rounds)} plus joining. Each game closes by itself.` : "Clo opens and closes the games. It does not play for you.")}</p>
      {#if play.running}
        <button class="btn-light" disabled={stopping} onclick={stop}><Square size={13} /> {stopping ? "Stopping" : "Stop"}</button>
      {:else}
        <button class="btn-light" disabled={starting || !chosen.length || (plan.random ? !kinds.length : !plan.games.length)} onclick={start}><Play size={13} /> Start {chosen.length} account{chosen.length === 1 ? "" : "s"}</button>
      {/if}
    </div>
  </div>
</section>

<style>
  .grid {
    display: grid;
    grid-template-columns: 360px minmax(0, 1fr);
    gap: 16px;
    align-items: start;
  }

  .col {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .card-title {
    margin: 0;
  }

  .hint {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--faint);
  }

  .bad {
    color: var(--bad);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .seg button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .kinds {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }

  .kinds li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    padding: 10px;
    border: 1px solid var(--line);
    border-radius: 11px;
    background: var(--card-inner);
  }

  .kinds strong {
    overflow: hidden;
    font-size: 12px;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .kinds small {
    font-size: 11px;
    color: var(--faint);
  }

  .art {
    display: flex;
    height: 38px;
    margin-bottom: 6px;
  }

  .art img {
    width: 38px;
    height: 38px;
    border: 2px solid var(--card-inner);
    border-radius: 10px;
  }

  .art img + img {
    margin-left: -10px;
  }

  .chosen {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .chosen li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: 10px;
  }

  .chosen img,
  .noicon {
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 7px;
    background: rgba(255, 255, 255, 0.06);
  }

  .chosen strong {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .chosen button {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 0;
    background: none;
    color: var(--faint);
    cursor: pointer;
  }

  .head,
  .foot,
  .set {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .set {
    font-size: 13px;
  }

  .set div {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .foot button {
    flex: none;
  }
</style>
