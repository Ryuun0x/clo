<script lang="ts">
  import { ExternalLink, FileText, TriangleAlert } from "@lucide/svelte";
  import { answer, asking } from "./ask.svelte";

  const SHOWN = 6;
  let dialog: HTMLDialogElement;
  const names = $derived(asking.question?.names ?? []);

  $effect(() => {
    if (asking.open && !dialog.open) dialog.showModal();
    else if (!asking.open && dialog.open) dialog.close();
  });
</script>

<dialog class="modal ask" bind:this={dialog} closedby="any" role="alertdialog" aria-labelledby="ask-title" aria-describedby="ask-text" onclose={() => asking.open && answer(false)}>
  {#if asking.question}
    <div class="top">
      <span class={["mark", { calm: asking.question.links }]}>{#if asking.question.links}<FileText size={18} />{:else}<TriangleAlert size={18} />{/if}</span>
      <div>
        <h2 id="ask-title">{asking.question.title}</h2>
        <p id="ask-text">{asking.question.text ?? ""}</p>
      </div>
    </div>
    {#if asking.question.links}
      <div class="links">
        {#each asking.question.links as link (link.label)}<button type="button" onclick={link.open}>{link.label} <ExternalLink size={12} /></button>{/each}
      </div>
    {/if}
    {#if names.length}
      <ul>
        {#each names.slice(0, SHOWN) as name, i (i)}<li class="secret">{name}</li>{/each}
        {#if names.length > SHOWN}<li class="rest">and {names.length - SHOWN} more</li>{/if}
      </ul>
    {/if}
    <div class="foot">
      <button type="button" class="btn-ghost" onclick={() => answer(false)}>Cancel</button>
      <button type="button" class={asking.question.links ? "btn-light" : "btn-danger"} onclick={() => answer(true)}>{asking.question.yes}</button>
    </div>
  {/if}
</dialog>

<style>
  .ask {
    width: min(400px, calc(100vw - 40px));
    padding: 20px;
  }

  .top {
    display: flex;
    gap: 14px;
  }

  .mark {
    flex: none;
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border: 1px solid rgba(248, 113, 113, 0.3);
    border-radius: 10px;
    background: rgba(248, 113, 113, 0.1);
    color: var(--bad);
  }

  .mark.calm {
    border-color: var(--accent-line);
    background: none;
    color: var(--accent);
  }

  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
    margin: 12px 0 0 52px;
  }

  .links button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: 12.5px;
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
  }

  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  p {
    margin: 5px 0 0;
    font-size: 12.5px;
    line-height: 1.5;
    color: var(--muted);
    text-wrap: pretty;
  }

  p:empty {
    display: none;
  }

  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 14px 0 0 52px;
    padding: 0;
    list-style: none;
  }

  li {
    max-width: 100%;
    padding: 4px 9px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    border: 1px solid var(--line);
    border-radius: 7px;
    background: var(--card-inner);
    font-size: 12px;
  }

  .rest {
    border-color: transparent;
    background: none;
    color: var(--muted);
  }

  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 20px;
  }

  .foot button {
    height: 34px;
    padding: 0 14px;
  }
</style>
