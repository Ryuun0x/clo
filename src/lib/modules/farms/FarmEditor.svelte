<script lang="ts">
  import { ask } from "../../ui/ask.svelte";
  import { untrack } from "svelte";
  import { Trash2, X } from "@lucide/svelte";
  import { accounts, labelOf, launchable } from "../accounts/store.svelte";
  import { markOf } from "../accounts/marks.svelte";
  import SavedLinks from "../launcher/SavedLinks.svelte";
  import { links as saved, type SavedLink } from "../launcher/links.svelte";
  import { games } from "../launcher/games.svelte";
  import Toggle from "../settings/Toggle.svelte";
  import { clock, farms, saveFarms, seatsOf, type Farm } from "./store.svelte";

  let { farm, onclose }: { farm: Farm; onclose: () => void } = $props();

  const start = untrack(() => $state.snapshot(farm) as Farm);
  const existing = untrack(() => farms.list.some((f) => f.id === start.id));
  let name = $state(start.name);
  let place = $state(start.placeId ? String(start.placeId) : "");
  let links = $state(start.servers.join("\n"));
  let each = $state(start.perServer ? String(start.perServer) : "");
  let timed = $state(!!start.hours);
  let from = $state(clock(start.hours?.from ?? 22 * 60));
  let to = $state(clock(start.hours?.to ?? 8 * 60));
  let picked = $state(new Set(start.accounts));
  let error = $state("");

  const known = $derived([...new Map([...games.favorites, ...games.recent].map((g) => [g.placeId, g])).values()].slice(0, 5));
  const groups = $derived([...new Set(accounts.map((a) => a.group))]);
  const minutes = (t: string) => Number(t.slice(0, 2)) * 60 + Number(t.slice(3));

  const draft = $derived<Farm>({
    ...start,
    name: name.trim(),
    accounts: accounts.filter((a) => picked.has(a.id)).map((a) => a.id),
    placeId: Number(place.trim()) || null,
    servers: links.split("\n").map((l) => l.trim()).filter(Boolean),
    perServer: Number(each) || null,
    hours: timed ? { from: minutes(from), to: minutes(to) } : null,
  });
  const plan = $derived(draft.servers.length ? seatsOf(draft).map((s) => s.ids.length).join(" + ") : "");
  const shared = $derived(
    farms.list.filter((f) => f.id !== start.id && f.accounts.some((id) => picked.has(id))).map((f) => f.name),
  );

  function open(d: HTMLDialogElement) {
    d.showModal();
  }

  const unsaved = $derived(draft.servers.find((s) => !saved.list.some((l) => l.link === s)) ?? "");

  function pickLink(l: SavedLink) {
    const have = draft.servers;
    links = (have.includes(l.link) ? have.filter((s) => s !== l.link) : [...have, l.link]).join("\n");
    if (!place.trim() && l.placeId) place = String(l.placeId);
  }

  function flip(ids: number[]) {
    const next = new Set(picked);
    const all = ids.every((id) => next.has(id));
    for (const id of ids) all ? next.delete(id) : next.add(id);
    picked = next;
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    error = "";
    if (place.trim() && !/^\d+$/.test(place.trim())) {
      error = "A Place ID is only digits";
      return;
    }
    try {
      await saveFarms(existing ? farms.list.map((f) => (f.id === start.id ? { ...draft, on: f.on } : f)) : [...farms.list, draft]);
      onclose();
    } catch (err) {
      error = String(err);
    }
  }

  async function remove() {
    const sure = await ask({ title: `Delete ${start.name}?`, text: "Its open clients close. The accounts stay in Clo.", yes: "Delete farm" });
    if (!sure) return;
    try {
      await saveFarms(farms.list.filter((f) => f.id !== start.id));
      onclose();
    } catch (err) {
      error = String(err);
    }
  }
</script>

<dialog class="modal side" {@attach open} {onclose} aria-labelledby="farm-title">
  <form onsubmit={save}>
    <div class="head">
      <h2 id="farm-title">{existing ? "Edit farm" : "New farm"}</h2>
      <button type="button" class="btn-ghost icon" aria-label="Close" onclick={onclose}><X size={14} /></button>
    </div>

    <label><span class="label">Name</span><input class="field" maxlength="40" placeholder="Boss golem" bind:value={name} /></label>

    <label>
      <span class="label">Private server links, or @player to follow, one per line</span>
      <textarea class="field" rows="4" spellcheck="false" placeholder="Empty: Roblox picks public servers" bind:value={links}></textarea>
    </label>
    <SavedLinks current={unsaved} placeId={draft.placeId} used={draft.servers} onpick={pickLink} />
    {#if draft.servers.length > 1}
      <label class="inline">
        <span class="label">Accounts per server</span>
        <input class="field small" inputmode="numeric" placeholder="Even" bind:value={each} />
        <small>{plan}</small>
      </label>
    {/if}

    <label>
      <span class="label">Place ID (not needed with a full link)</span>
      <input class="field" inputmode="numeric" bind:value={place} />
    </label>
    {#if known.length}
      <div class="chips">
        {#each known as g (g.placeId)}<button type="button" class={["btn-ghost", { on: place === String(g.placeId) }]} onclick={() => (place = String(g.placeId))}>{g.name}</button>{/each}
      </div>
    {/if}

    <div class="inline">
      <span class="grow">Only at certain hours</span>
      {#if timed}
        <input class="field time" type="time" aria-label="From" bind:value={from} />
        <span class="label">to</span>
        <input class="field time" type="time" aria-label="To" bind:value={to} />
      {/if}
      <Toggle label="Only at certain hours" checked={timed} onchange={(on) => (timed = on)} />
    </div>

    <div class="inline">
      <span class="grow">Accounts <small>{picked.size} picked</small></span>
      <button type="button" class="btn-ghost" onclick={() => flip(launchable(accounts).map((a) => a.id))}>All</button>
      {#if groups.length > 1}
        {#each groups as g (g)}<button type="button" class="btn-ghost" onclick={() => flip(accounts.filter((a) => a.group === g).map((a) => a.id))}>{g}</button>{/each}
      {/if}
    </div>
    <ul>
      {#each accounts as a (a.id)}
        <li>
          <label class={{ picked: picked.has(a.id) }} style:--mark={markOf(a)}>
            <input type="checkbox" checked={picked.has(a.id)} onchange={() => flip([a.id])} />
            <span class="secret">{labelOf(a)}</span>
            {#if a.isMain}<small>MAIN</small>{:else if a.cookie === "invalid" || a.cookie === "banned"}<small class="bad">Signed out</small>{/if}
          </label>
        </li>
      {/each}
    </ul>
    {#if shared.length}<p class="hint">Some of these are also in {shared.join(", ")}. The farm listed first gets them.</p>{/if}

    <div class="foot">
      {#if error}<p class="bad" role="alert">{error}</p>{/if}
      <div class="inline">
        {#if existing}<button type="button" class="btn-ghost danger" onclick={remove}><Trash2 size={13} /> Delete</button>{/if}
        <span class="grow"></span>
        <button type="button" class="btn-ghost" onclick={onclose}>Cancel</button>
        <button class="btn-light" disabled={!name.trim() || picked.size === 0}>{existing ? "Save" : "Create and start"}</button>
      </div>
    </div>
  </form>
</dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .head,
  .inline {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .head {
    justify-content: space-between;
  }

  h2 {
    margin: 0;
  }

  label:not(.inline) {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .grow {
    flex: 1;
    font-weight: 550;
  }

  textarea.field {
    height: auto;
    padding: 9px 12px;
    font-size: 12px;
    line-height: 1.5;
    resize: vertical;
  }

  .small {
    width: 76px;
  }

  .time {
    width: 104px;
  }

  .time::-webkit-calendar-picker-indicator {
    display: none;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: -8px;
  }

  .chips .on {
    border-color: var(--accent-line);
    color: var(--accent);
  }

  small,
  .hint {
    font-size: 12px;
    font-weight: 400;
    color: var(--faint);
  }

  ul {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li label:not(.inline) {
    flex-direction: row;
    align-items: center;
    gap: 9px;
    height: 36px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: 9px;
    background: var(--card-inner);
    box-shadow: inset 3px 0 0 var(--mark, transparent);
    font-size: 13px;
    cursor: pointer;
  }

  li label.picked:not(.inline) {
    border-color: var(--accent-line);
    background: var(--accent-soft);
  }

  li span {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  p {
    margin: 0;
  }

  .bad {
    color: var(--bad);
  }

  .foot {
    position: sticky;
    bottom: -24px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: auto;
    padding: 14px 0 24px;
    background: var(--popover);
  }

  .icon {
    width: 32px;
    padding: 0;
    justify-content: center;
  }
</style>
