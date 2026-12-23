<script lang="ts">
  import type { Snippet } from "svelte";
  import { ChevronDown } from "@lucide/svelte";
  import { slide } from "svelte/transition";

  let {
    title,
    text = "",
    more = "",
    status = "",
    children,
    sub,
    open: subOpen = true,
  }: { open?: boolean; title: string; text?: string; more?: string; status?: string; children?: Snippet; sub?: Snippet } = $props();

  let open = $state(false);
</script>

<div class="row">
  <div class="text">
    <strong>{title}</strong>
    {#if text}
      <span>
        {text}
        {#if more}
          <button class={["more", { open }]} aria-label="More about {title}" aria-expanded={open} onclick={() => (open = !open)}><ChevronDown size={12} /></button>
        {/if}
      </span>
    {/if}
    {#if open && more}<p class="detail" transition:slide={{ duration: 180 }}>{more}</p>{/if}
    {#if status}<em class="status">{status}</em>{/if}
  </div>
  {#if children}<div class="control">{@render children()}</div>{/if}
</div>
{#if sub && subOpen}
  <div class="sub" transition:slide={{ duration: 200 }}>{@render sub()}</div>
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    padding: 14px 0;
    border-top: 1px solid var(--line);
  }

  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  strong {
    font-weight: 600;
  }

  .text span,
  .detail {
    max-width: 62ch;
    font-size: 12px;
    line-height: 1.5;
    color: var(--faint);
  }

  .detail {
    margin: 2px 0 0;
    color: var(--muted);
  }

  .status {
    font-style: normal;
    font-size: 11px;
    color: var(--muted);
  }

  .status::before {
    content: "";
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 6px;
    border-radius: 50%;
    background: var(--good, #3ecf8e);
    vertical-align: 1px;
  }

  .more {
    display: inline-grid;
    place-items: center;
    width: 18px;
    height: 18px;
    margin-left: 2px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: none;
    color: var(--faint);
    vertical-align: -4px;
    cursor: pointer;
    transition: transform 200ms var(--ease-out);
  }

  .more.open {
    transform: rotate(180deg);
  }

  .control {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: none;
  }

  .sub {
    margin: 0 0 14px;
    padding: 4px 16px;
    border-radius: var(--radius-sm, 10px);
    background: rgba(255, 255, 255, 0.025);
    border: 1px solid var(--line);
  }

  .sub :global(.row:first-child) {
    border-top: 0;
  }

  @media (prefers-reduced-motion: reduce) {
    .more {
      transition: none;
    }
  }
</style>
