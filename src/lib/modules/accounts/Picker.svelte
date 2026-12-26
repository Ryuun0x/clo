<script lang="ts">
  import { Check, ChevronDown, Search } from "@lucide/svelte";
  import Avatar from "./Avatar.svelte";
  import { aliasGroups } from "./marks";
  import type { Account } from "./store.svelte";

  type Props = {
    list: Account[];
    picked: number[];
    disabled?: boolean;
    blocked?: (a: Account) => string;
    note?: (a: Account) => { text: string; tone?: "ok" | "bad" } | undefined;
  };
  let { list, picked = $bindable(), disabled = false, blocked = () => "", note = () => undefined }: Props = $props();

  let query = $state("");

  const chosen = $derived(new Set(picked));
  const free = $derived(list.filter((a) => !blocked(a)));
  const words = $derived(query.trim().toLowerCase());
  const shown = $derived(words ? list.filter((a) => `${a.name} ${a.displayName} ${a.alias}`.toLowerCase().includes(words)) : list);
  const groups = $derived(aliasGroups(shown));

  function set(ids: number[], on: boolean) {
    const next = new Set(picked);
    for (const id of ids) on ? next.add(id) : next.delete(id);
    picked = [...next];
  }

  const under = (a: Account, key: string) => note(a)?.text || blocked(a) || (key === "" && a.alias) || (a.displayName !== a.name ? a.displayName : "");
  const canPick = (accounts: Account[]) => accounts.filter((a) => !blocked(a)).map((a) => a.id);
</script>

<div class="bar">
  <label class="find">
    <Search size={14} />
    <input placeholder="Find a name or alias" aria-label="Find an account" bind:value={query} />
  </label>
  <button class="btn-ghost" {disabled} onclick={() => set(canPick(shown), true)}>{words ? "Pick found" : "All"}</button>
  <button class="btn-ghost" disabled={disabled || !picked.length} onclick={() => (picked = [])}>Clear</button>
</div>

<div class="groups">
  {#each groups as g (g.key)}
    {const ids = $derived(canPick(g.accounts))}
    {const on = $derived(ids.filter((id) => chosen.has(id)).length)}
    <details open>
      <summary>
        <input
          type="checkbox"
          aria-label="Pick everyone in {g.name}"
          checked={on > 0 && on === ids.length}
          indeterminate={on > 0 && on < ids.length}
          disabled={disabled || !ids.length}
          onchange={() => set(ids, on < ids.length)}
        />
        <strong>{g.name}</strong>
        <span class={{ some: on }}>{on} of {g.accounts.length}</span>
        <ChevronDown size={14} />
      </summary>
      <ul>
        {#each g.accounts as a (a.id)}
          {const why = $derived(blocked(a))}
          {const said = $derived(note(a))}
          {const is = $derived(chosen.has(a.id) && (!why || disabled))}
          <li>
            <label class={{ on: is, off: why && !said }} title={said?.text || why || a.displayName}>
              <input type="checkbox" checked={is} disabled={disabled || !!why} onchange={() => set([a.id], !is)} />
              <span class="face"><Avatar src={a.avatarUrl} size={32} />{#if is}<i><Check size={10} strokeWidth={3.5} /></i>{/if}</span>
              <span class="who">
                <b class="secret">{a.name}</b>
                {#if under(a, g.key)}<small class={[said?.tone, { secret: !said && !why }]}>{under(a, g.key)}</small>{/if}
              </span>
            </label>
          </li>
        {/each}
      </ul>
    </details>
  {:else}
    <p>{words ? "No account matches." : "Accounts that are signed in show up here."}</p>
  {/each}
</div>
{#if free.length < list.length && !disabled}<p>{list.length - free.length} can't be picked right now.</p>{/if}

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .find {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    height: 36px;
    margin-right: 6px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--field);
    color: var(--faint);
    transition: border-color 150ms ease;
  }

  .find:focus-within {
    border-color: var(--accent-line);
  }

  .find input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }

  .groups {
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-height: 460px;
    padding-right: 4px;
    overflow-y: auto;
  }

  summary {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 2px 8px;
    background: var(--card);
    font-size: 13px;
    cursor: pointer;
    list-style: none;
  }

  summary input:indeterminate {
    border-color: var(--accent);
    background: linear-gradient(var(--on-accent), var(--on-accent)) center / 8px 2px no-repeat var(--accent);
  }

  summary span {
    margin-left: auto;
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--faint);
  }

  summary .some {
    color: var(--accent);
  }

  summary > :global(svg) {
    color: var(--faint);
    transition: transform 180ms var(--ease-out);
  }

  details:not([open]) summary > :global(svg) {
    transform: rotate(-90deg);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(158px, 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li label {
    min-height: 52px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 10px;
    border: 1px solid var(--line);
    border-radius: 11px;
    background: var(--card-inner);
    cursor: pointer;
    transition:
      border-color 150ms ease,
      background-color 150ms ease;
  }

  li label.on {
    border-color: var(--accent-line);
    background: var(--accent-soft);
  }

  li label.off {
    opacity: 0.45;
    cursor: default;
  }

  li label:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  li input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .face {
    position: relative;
    display: flex;
    flex: none;
  }

  .face i {
    position: absolute;
    right: -4px;
    bottom: -3px;
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    border: 2px solid var(--card);
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    box-sizing: content-box;
    margin: -2px;
  }

  .who {
    display: flex;
    flex-direction: column;
    gap: 2px;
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

  .who small {
    font-size: 11px;
    color: var(--faint);
  }

  .who small.ok {
    color: var(--accent);
  }

  .who small.bad {
    color: var(--bad);
  }

  p {
    margin: 0;
    font-size: 12px;
    color: var(--faint);
  }

  @media (hover: hover) and (pointer: fine) {
    li label:not(.on, .off):hover {
      border-color: var(--line-strong);
    }
  }
</style>
