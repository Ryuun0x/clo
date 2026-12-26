<script module lang="ts">
  const SAMPLES = [
    { id: 607785314, name: "Shirt", when: "Always" },
    { id: 398633812, name: "Pants", when: "Always" },
    { id: 7193405096, name: "Hair", when: "Always" },
    { id: 417457461, name: "Hat", when: "Sometimes" },
    { id: 376527500, name: "Face", when: "Sometimes" },
    { id: 0, name: "Back", when: "If owned" },
  ];
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { Copy, Dices, Gift, History, Play as Go, Search, Shirt, Tag, User } from "@lucide/svelte";
  import { aliasGroups } from "../accounts/marks";
  import { ago, history } from "../accounts/history.svelte";
  import Picker from "../accounts/Picker.svelte";
  import { accounts, type Account } from "../accounts/store.svelte";
  import { segPill } from "../../ui/segPill";
  import ItemTile from "./ItemTile.svelte";
  import Play from "./Play.svelte";
  import Progress from "./Progress.svelte";
  import { carryOn, dress, forget, leftOf, picture, preview, warm, watch } from "./warmRun.svelte";

  let looking = $state(false);

  const ready = $derived(accounts.filter((a) => a.cookie === "valid"));
  const chosen = $derived(ready.filter((a) => warm.picked.includes(a.id) && !skipped(a)));
  const count = $derived(chosen.length);
  const left = $derived(warm.last && !warm.running ? leftOf(warm.last) : []);

  onMount(() => {
    watch();
  });

  const day = (ms: number) => new Date(ms).toLocaleString([], { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" });
  const worn = (a: Account) => (warm.dressed[a.userId] ? `Dressed ${ago(warm.dressed[a.userId] / 1000, history.now)}` : "");
  const skipped = (a: Account) => (warm.skip ? worn(a) : "");
  const note = (a: Account) => (!warm.skip && worn(a) ? { text: worn(a) } : undefined);

  $effect(() => {
    if (warm.random) for (const s of SAMPLES) if (s.id) picture(s.id);
  });

  async function look(e?: SubmitEvent) {
    e?.preventDefault();
    if (!warm.source.trim()) return;
    looking = true;
    await preview(warm.source);
    looking = false;
  }

  function useAccount(e: Event & { currentTarget: HTMLSelectElement }) {
    warm.source = e.currentTarget.value;
    e.currentTarget.value = "";
    look();
  }
</script>

<section class="card page-head">
  <div class="icon-tile"><Shirt size={20} /></div>
  <div class="title">
    <h1>Account Warmer</h1>
    <p>{warm.notice || "Give your accounts outfits and let them play some games"}</p>
  </div>
  <div class="seg" role="group" aria-label="What to do" {@attach segPill}>
    <button class={{ active: warm.tab === "outfits" }} aria-pressed={warm.tab === "outfits"} onclick={() => (warm.tab = "outfits")}>Outfits</button>
    <button class={{ active: warm.tab === "play" }} aria-pressed={warm.tab === "play"} onclick={() => (warm.tab = "play")}>Play games</button>
  </div>
</section>

{#if warm.tab === "play"}
  <Play />
{:else}
  {#if left.length && warm.last}
    <section class="card resume pop">
      <History size={18} />
      <div>
        <strong>{left.length} account{left.length === 1 ? " is" : "s are"} not finished</strong>
        <span>{warm.last.source ? `The look of ${warm.last.source.name}` : "Random outfits"}, started {day(warm.last.started)}. Accounts that are done stay as they are.</span>
      </div>
      <button class="btn-ghost tall" onclick={forget}>Dismiss</button>
      <button class="btn-light" onclick={carryOn}><Go size={13} /> Continue</button>
    </section>
  {/if}
  <Progress />
  <section class="grid">
    <div class="card col">
      <div class="head">
        <h2 class="card-title">1 · The look</h2>
        <div class="seg small" role="group" aria-label="Kind of look" {@attach segPill}>
          <button class={{ active: !warm.random }} disabled={warm.running} aria-pressed={!warm.random} onclick={() => (warm.random = false)}><Copy size={13} /> Copy</button>
          <button class={{ active: warm.random }} disabled={warm.running} aria-pressed={warm.random} onclick={() => (warm.random = true)}><Dices size={13} /> Random</button>
        </div>
      </div>

      {#if warm.random}
        <ul class="tiles three">
          {#each SAMPLES as s (s.name)}<ItemTile id={s.id} name={s.name} tag={s.when} />{/each}
        </ul>
        <p class="hint">Every account gets its own mix. Body and colors stay. Press Dress again for a new one.</p>
      {:else}
        <form class="find" onsubmit={look}>
          <input class="field" placeholder="Roblox username or user id" aria-label="Roblox username or user id" bind:value={warm.source} />
          <button class="btn-light" aria-label="Preview" disabled={looking || !warm.source.trim()}><Search size={14} /></button>
        </form>
        {#if accounts.length}
          <select class="field" onchange={useAccount} aria-label="Copy one of your accounts">
            <option value="" hidden>or copy one of your accounts...</option>
            {#each aliasGroups(accounts) as g (g.key)}
              <optgroup label={g.name}>
                {#each g.accounts as a (a.id)}<option value={String(a.userId)}>{a.name}</option>{/each}
              </optgroup>
            {/each}
          </select>
        {/if}
        <div class="stage">
          {#if warm.figure}<img class="pop secret" src={warm.figure} alt="" />{:else}<span class="blank"><User size={44} /></span>{/if}
          {#if warm.look}
            <strong class="secret">{warm.look.name}</strong>
            <small>{warm.look.avatarType}, {warm.look.items.length} item{warm.look.items.length === 1 ? "" : "s"}</small>
          {:else}
            <small>{looking ? "Looking" : "Any public avatar works"}</small>
          {/if}
        </div>
        {#if warm.look?.items.length}
          <ul class="tiles">
            {#each warm.look.items as item (item.id)}<ItemTile id={item.id} name={item.name} />{/each}
          </ul>
        {/if}
      {/if}

      <label class="opt">
        <History size={16} />
        <div>
          <strong>Skip dressed accounts</strong>
          <span>Turn off to give them a new look.</span>
        </div>
        <input type="checkbox" role="switch" class="switch" disabled={warm.running} bind:checked={warm.skip} />
      </label>
      <label class="opt">
        <Tag size={16} />
        <div>
          <strong>Get missing free items</strong>
          <span>Only items that cost 0 Robux.</span>
        </div>
        <input type="checkbox" role="switch" class="switch" disabled={warm.running} bind:checked={warm.getFree} />
      </label>
      <label class="opt">
        <Gift size={16} />
        <div>
          <strong>Claim official gifts</strong>
          <span>Free hats, accessories and emotes from Roblox.</span>
        </div>
        <input type="checkbox" role="switch" class="switch" disabled={warm.running} bind:checked={warm.gifts} />
      </label>
    </div>

    <div class="card col">
      <div class="head">
        <h2 class="card-title">2 · Who wears it</h2>
        <button class="btn-light" disabled={(!warm.random && !warm.look) || !count || warm.running} onclick={() => dress(chosen)}>
          <Shirt size={14} />
          {warm.running ? "Dressing" : count ? `Dress ${count} account${count === 1 ? "" : "s"}` : "Pick accounts"}
        </button>
      </div>
      <Picker list={ready} bind:picked={warm.picked} disabled={warm.running} blocked={skipped} {note} />
    </div>
  </section>
{/if}

<style>
  .resume {
    display: flex;
    align-items: center;
    gap: 12px;
    border-color: var(--accent-line);
    font-size: 13px;
  }

  .resume > :global(svg) {
    flex: none;
    color: var(--accent);
  }

  .resume div {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
  }

  .resume span {
    font-size: 12px;
    color: var(--faint);
  }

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

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 36px;
  }

  .card-title {
    margin: 0;
  }

  .seg button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .find {
    display: flex;
    gap: 8px;
  }

  .find .field {
    flex: 1;
    min-width: 0;
  }

  .hint {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--faint);
  }

  .stage {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    padding: 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: radial-gradient(60% 55% at 50% 45%, var(--accent-soft), transparent 75%), var(--card-inner);
  }

  .stage img,
  .blank {
    display: grid;
    place-items: center;
    width: 210px;
    height: 210px;
    object-fit: contain;
    color: var(--faint);
  }

  .stage small {
    font-size: 11.5px;
    color: var(--faint);
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
    max-height: 210px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .tiles.three {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    max-height: none;
  }

  .opt {
    display: flex;
    align-items: center;
    gap: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
    font-size: 13px;
    cursor: pointer;
  }

  .opt > :global(svg) {
    flex: none;
    color: var(--accent);
  }

  .opt div {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
  }

  .opt span {
    font-size: 11px;
    color: var(--faint);
  }

  @media (max-width: 1080px) {
    .grid {
      grid-template-columns: 300px minmax(0, 1fr);
    }
  }
</style>
