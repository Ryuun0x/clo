<script lang="ts">
  import { Search, Star, X, Users, LoaderCircle, ThumbsUp } from "@lucide/svelte";
  import { slide } from "svelte/transition";
  import { segPill } from "../../ui/segPill";
  import { target } from "./store.svelte";
  import { games, searchGames, isFavorite, setFavorite, type Game } from "./games.svelte";

  let { onpick }: { onpick?: (game: Game) => void } = $props();

  let query = $state("");
  let results = $state<Game[]>([]);
  let searching = $state(false);
  let error = $state("");
  let list = $state<"favorites" | "recent">(games.favorites.length ? "favorites" : "recent");
  let timer: ReturnType<typeof setTimeout> | undefined;
  let asked = 0;

  const picked = $derived(target.game && String(target.game.placeId) === target.placeId.trim() ? target.game : null);
  let stats = $state<Game | null>(null);
  let looked = 0;

  $effect(() => {
    const place = onpick ? 0 : Number(target.placeId.trim());
    if (!Number.isInteger(place) || place <= 0) {
      stats = null;
      return;
    }
    const mine = ++looked;
    const wait = setTimeout(async () => {
      try {
        const [game] = await searchGames(String(place));
        if (mine !== looked || !game) return;
        stats = game;
        target.game = { placeId: game.placeId, name: game.name, icon: game.icon };
      } catch {
        if (mine === looked) stats = null;
      }
    }, 400);
    return () => clearTimeout(wait);
  });
  const saved = $derived(list === "favorites" ? games.favorites : games.recent);

  function typed() {
    clearTimeout(timer);
    error = "";
    if (!query.trim()) {
      results = [];
      searching = false;
      return;
    }
    searching = true;
    timer = setTimeout(run, 350);
  }

  async function run() {
    const mine = ++asked;
    try {
      const found = await searchGames(query);
      if (mine !== asked) return;
      results = found;
      error = found.length ? "" : "No games found";
    } catch (err) {
      if (mine === asked) error = String(err);
    } finally {
      if (mine === asked) searching = false;
    }
  }

  function pick(game: Game) {
    query = "";
    results = [];
    if (onpick) return onpick(game);
    target.placeId = String(game.placeId);
    target.game = { placeId: game.placeId, name: game.name, icon: game.icon };
    target.jobId = "";
    target.vip = "";
  }

  function clear() {
    target.placeId = "";
    target.game = null;
  }

  async function star(game: Game) {
    try {
      await setFavorite({ ...game, players: undefined }, !isFavorite(game.placeId));
    } catch (err) {
      error = String(err);
    }
  }

  const short = (n?: number) => (n === undefined ? "—" : Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 }).format(n));
  const players = (n?: number) => (n === undefined ? "" : n >= 1000 ? `${(n / 1000).toFixed(n >= 10000 ? 0 : 1)}k playing` : `${n} playing`);
</script>

{#snippet row(game: Game, i: number)}
  <li style="--i: {i}">
    <button class="pick" onclick={() => pick(game)} title="Use {game.name}">
      {#if game.icon}<img src={game.icon} alt="" />{:else}<span class="noicon"></span>{/if}
      <span class="name">
        <strong>{game.name}</strong>
        <small>{#if game.players !== undefined}<Users size={10} /> {players(game.players)} · {/if}{game.placeId}</small>
      </span>
    </button>
    <button class={["star", { on: isFavorite(game.placeId) }]} aria-label={isFavorite(game.placeId) ? `Remove ${game.name} from favorites` : `Add ${game.name} to favorites`} aria-pressed={isFavorite(game.placeId)} onclick={() => star(game)}>
      <Star size={14} />
    </button>
  </li>
{/snippet}

<div class="picker">
  {#if !onpick}<span class="label">Game</span>{/if}
  {#if picked && !onpick}
    <div class="chosen pop">
      {#if picked.icon}<img src={picked.icon} alt="" />{:else}<span class="noicon"></span>{/if}
      <span class="name"><strong>{picked.name}</strong><small>{picked.placeId}</small></span>
      <button class={["star", { on: isFavorite(picked.placeId) }]} aria-label="Favorite {picked.name}" aria-pressed={isFavorite(picked.placeId)} onclick={() => star({ ...picked, universeId: 0 } as Game)}><Star size={14} /></button>
      <button class="star" aria-label="Clear game" onclick={clear}><X size={14} /></button>
      {#if stats && stats.placeId === picked.placeId}
        <dl class="stats">
          <div><dt><Users size={11} /> Online</dt><dd>{short(stats.players)}</dd></div>
          <div><dt><Star size={11} /> Favorites</dt><dd>{short(stats.favorites)}</dd></div>
          <div><dt><ThumbsUp size={11} /> Likes</dt><dd>{short(stats.likes)}</dd></div>
        </dl>
      {/if}
    </div>
  {/if}
  <label class="search">
    {#if searching}<LoaderCircle size={14} class="spin" />{:else}<Search size={14} />{/if}
    <input class="field" placeholder="Search games or paste a Place ID" aria-label="Search games" bind:value={query} oninput={typed} />
  </label>

  {#if query.trim()}
    {#if error}
      <p class="hint">{error}</p>
    {:else if results.length}
      <ul class="results stagger" transition:slide={{ duration: 180 }}>
        {#each results as g, i (g.placeId)}{@render row(g, i)}{/each}
      </ul>
    {/if}
  {:else}
    <div class="seg small" role="group" aria-label="Saved games" {@attach segPill}>
      <button class={{ active: list === "favorites" }} aria-pressed={list === "favorites"} onclick={() => (list = "favorites")}>Favorites ({games.favorites.length})</button>
      <button class={{ active: list === "recent" }} aria-pressed={list === "recent"} onclick={() => (list = "recent")}>Recent ({games.recent.length})</button>
    </div>
    {#if saved.length}
      <ul class="results stagger">
        {#each saved as g, i (g.placeId)}{@render row(g, i)}{/each}
      </ul>
    {:else}
      <p class="hint">{list === "favorites" ? "Star a game to keep it here." : "Games you launch into show up here."}</p>
    {/if}
  {/if}
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .search {
    position: relative;
    display: flex;
    align-items: center;
    color: var(--faint);
  }

  .search :global(svg) {
    position: absolute;
    left: 12px;
    pointer-events: none;
  }

  .search .field {
    flex: 1;
    padding-left: 34px;
  }

  .search :global(.spin) {
    animation: spin 800ms linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .seg {
    align-self: flex-start;
  }

  .seg button {
    height: 26px;
    padding: 0 10px;
    font-size: 11px;
  }

  .results {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 240px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .results li {
    display: flex;
    align-items: center;
    border-radius: 8px;
    transition: background-color 150ms ease;
  }

  @media (hover: hover) and (pointer: fine) {
    .results li:hover {
      background: rgba(255, 255, 255, 0.04);
    }
  }

  .pick {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .pick:active {
    transform: scale(0.98);
  }

  img,
  .noicon {
    flex: none;
    width: 34px;
    height: 34px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.06);
    object-fit: cover;
  }

  .name {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .name strong {
    overflow: hidden;
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .name small {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--faint);
    font-family: ui-monospace, Consolas, monospace;
  }

  .chosen {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 8px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.03);
  }

  .chosen .name {
    flex: 1;
  }

  .chosen img,
  .chosen .noicon {
    width: 48px;
    height: 48px;
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
    width: 100%;
    margin: 2px 0 0;
  }

  .stats dt {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 10px;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--faint);
  }

  .stats dd {
    margin: 2px 0 0;
    font-size: 14px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .star {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: 7px;
    background: none;
    color: var(--faint);
    cursor: pointer;
    transition:
      color 150ms ease,
      transform 120ms var(--ease-out);
  }

  .star:active {
    transform: scale(0.9);
  }

  .star.on {
    color: #f5c542;
  }

  .star.on :global(svg) {
    fill: currentColor;
  }

  .hint {
    margin: 0;
    font-size: 11px;
    color: var(--faint);
  }

  @media (prefers-reduced-motion: reduce) {
    .search :global(.spin) {
      animation: none;
    }
  }
</style>
