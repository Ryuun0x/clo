<script lang="ts">
  import { Minus, Plus } from "@lucide/svelte";

  let {
    value,
    onchange,
    label,
    unit = "",
    min = 0,
    max = 100000,
    step = 1,
    optional = false,
    fallback = 0,
  }: {
    value: number | null;
    onchange: (v: number | null) => void;
    label: string;
    unit?: string;
    min?: number;
    max?: number;
    step?: number;
    optional?: boolean;
    fallback?: number;
  } = $props();

  let shown = $derived(value);
  let saving: ReturnType<typeof setTimeout> | undefined;

  function typed(e: Event & { currentTarget: HTMLInputElement }) {
    clearTimeout(saving);
    const n = Math.round(Number(e.currentTarget.value));
    if (Number.isFinite(n)) onchange(n);
  }

  function bump(by: number) {
    const next = Math.min(max, Math.max(min, (shown ?? 0) + by));
    shown = next;
    clearTimeout(saving);
    saving = setTimeout(() => onchange(next), 300);
  }
</script>

{#if shown !== null}
  <div class="stepper field">
    <button type="button" tabindex="-1" aria-label="Lower {label}" disabled={shown <= min} onclick={() => bump(-step)}><Minus size={12} /></button>
    <input type="number" {min} {max} aria-label={label} value={shown} onchange={typed} />
    <button type="button" tabindex="-1" aria-label="Raise {label}" disabled={shown >= max} onclick={() => bump(step)}><Plus size={12} /></button>
  </div>
  {#if unit}<span class="unit">{unit}</span>{/if}
{/if}
{#if optional}
  <input
    type="checkbox"
    role="switch"
    class="switch"
    aria-label={label}
    checked={value !== null}
    onchange={(e) => {
      clearTimeout(saving);
      onchange(e.currentTarget.checked ? fallback : null);
    }}
  />
{/if}

<style>
  .stepper {
    display: flex;
    align-items: center;
    width: 116px;
    padding: 0 3px;
  }

  .stepper:focus-within {
    border-color: var(--accent-line);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .stepper input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: none;
    text-align: center;
    font-family: ui-monospace, Consolas, monospace;
    font-size: 12px;
    appearance: textfield;
  }

  .stepper input::-webkit-inner-spin-button {
    appearance: none;
  }

  .stepper button {
    flex: none;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--muted);
  }

  .stepper button:active:not(:disabled) {
    transform: scale(0.88);
  }

  @media (hover: hover) and (pointer: fine) {
    .stepper button:hover:not(:disabled) {
      background: var(--accent-soft);
      color: var(--accent);
    }
  }

  .unit {
    min-width: 22px;
    font-size: 12px;
    color: var(--faint);
  }
</style>
