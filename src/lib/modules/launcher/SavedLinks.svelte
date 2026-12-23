<script lang="ts">
  import { ask } from "../../ui/ask.svelte";
  import { Bookmark, Trash2 } from "@lucide/svelte";
  import { links, removeLink, saveLink, type SavedLink } from "./links.svelte";

  let { current, placeId, used, onpick }: { current: string; placeId: number | null; used: string[]; onpick: (link: SavedLink) => void } = $props();

  let name = $state("");
  let error = $state("");

  const link = $derived(current.trim());
  const isNew = $derived(!!link && !links.list.some((l) => l.link === link));

  async function act(work: Promise<unknown>) {
    error = "";
    try {
      await work;
      return true;
    } catch (err) {
      error = String(err);
      return false;
    }
  }

  async function save() {
    if (name.trim() && (await act(saveLink({ name, link, placeId })))) name = "";
  }

  async function remove(l: SavedLink) {
    if (await ask({ title: `Delete ${l.name}?`, text: "Farms that already use this link keep it.", yes: "Delete link" })) act(removeLink(l.link));
  }
</script>

<div class="saved">
  {#if isNew}
    <div class="new">
      <input
        class="field"
        maxlength="40"
        aria-label="Name for this link"
        placeholder="Name this link to save it"
        bind:value={name}
        onkeydown={(e) => {
          if (e.key !== "Enter") return;
          e.preventDefault();
          save();
        }}
      />
      <button type="button" class="btn-ghost" disabled={!name.trim()} onclick={save}><Bookmark size={13} /> Save link</button>
    </div>
  {/if}
  {#if links.list.length}
    <ul aria-label="Saved links">
      {#each links.list as l (l.link)}
        <li class={{ on: used.includes(l.link) }}>
          <button type="button" class="pick" aria-pressed={used.includes(l.link)} onclick={() => onpick(l)}>{l.name}</button>
          <button type="button" class="del" aria-label={`Delete saved link ${l.name}`} title="Delete" onclick={() => remove(l)}>
            <Trash2 size={12} />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
</div>

<style>
  .saved {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .saved:empty {
    display: none;
  }

  .new {
    display: flex;
    gap: 8px;
  }

  .new .field {
    flex: 1;
    min-width: 0;
  }

  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    max-width: 100%;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--card-inner);
  }

  li.on {
    border-color: var(--accent-line);
    background: var(--accent-soft);
  }

  li button {
    height: 30px;
    border: 0;
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }

  .pick {
    padding: 0 2px 0 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }

  .del {
    display: grid;
    place-items: center;
    min-width: 28px;
    padding: 0 8px;
  }

  .del:hover,
  p {
    color: var(--bad);
  }

  p {
    margin: 0;
    font-size: 12px;
  }
</style>
