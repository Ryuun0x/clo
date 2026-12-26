<script lang="ts">
  import { Shirt } from "@lucide/svelte";
  import { warm } from "./warmRun.svelte";

  let { id, name, tag = "", tone = "" }: { id: number; name: string; tag?: string; tone?: "new" | "dim" | "" } = $props();
</script>

<li class={["pop", tone]} title={name}>
  {#if warm.pictures[id]}<img src={warm.pictures[id]} alt="" />{:else}<span class="blank"><Shirt size={18} /></span>{/if}
  <span class="name">{name}</span>
  {#if tag}<small>{tag}</small>{/if}
</li>

<style>
  li {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    min-width: 0;
    padding: 8px 6px;
    border: 1px solid var(--line);
    border-radius: 11px;
    background: var(--card-inner);
    text-align: center;
  }

  img,
  .blank {
    display: grid;
    place-items: center;
    width: 54px;
    height: 54px;
    object-fit: contain;
    color: var(--faint);
  }

  .name {
    width: 100%;
    overflow: hidden;
    font-size: 11px;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  small {
    font-size: 10.5px;
    color: var(--faint);
  }

  .dim {
    opacity: 0.5;
  }

  .new {
    border-color: var(--accent-line);
    background: var(--accent-soft);
  }

  .new small {
    color: var(--accent);
  }
</style>
