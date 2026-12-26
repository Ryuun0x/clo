<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { goto } from "$app/navigation";
  import { Search, UserRound, Minus, Square, X, CornerDownLeft } from "@lucide/svelte";
  import { nav } from "./nav";
  import { cancelLaunches, launcher } from "../modules/launcher/store.svelte";
  import { bridge } from "../modules/bridge/store.svelte";
  import { retrying } from "../modules/relauncher/store.svelte";
  import { switchSync, sync } from "../modules/sync/store.svelte";
  import Logo from "../ui/Logo.svelte";
  import { accounts, labelOf } from "../modules/accounts/store.svelte";
  import PrivacyButton from "../ui/PrivacyButton.svelte";

  const win = getCurrentWindow();
  let query = $state("");
  let open = $state(false);
  let index = $state(0);
  let input: HTMLInputElement;

  const results = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return nav.slice(0, 6);
    const people = accounts
      .filter((a) => `${a.alias} ${a.name} ${a.displayName}`.toLowerCase().includes(q))
      .slice(0, 5)
      .map((a) => ({ href: `/accounts?open=${a.id}`, label: labelOf(a), icon: UserRound, secret: true }));
    return [...nav.filter((n) => `${n.label} ${n.keywords}`.toLowerCase().includes(q)), ...people];
  });

  const chips = $derived([
    { label: `${launcher.running.length} running`, href: "/clients", live: launcher.running.length > 0 },
    { label: `${bridge.hubs.filter((h) => !h.stalled).length} hub${bridge.hubs.filter((h) => !h.stalled).length === 1 ? "" : "s"}`, href: "/clients?hubs", live: bridge.hubs.some((h) => !h.stalled) },
    { label: `${accounts.filter((a) => a.cookie === "valid").length}/${accounts.length} valid`, href: "/accounts", live: false },
  ]);

  function go(href: string) {
    query = "";
    open = false;
    input.blur();
    goto(href);
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = results.length;
      if (n) index = (index + (e.key === "ArrowDown" ? 1 : n - 1)) % n;
    } else if (e.key === "Enter" && results[index]) go(results[index].href);
    else if (e.key === "Escape") {
      query = "";
      input.blur();
    }
  }

  function onGlobalKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      input.focus();
    }
  }

  $effect(() => {
    void query;
    index = 0;
  });
</script>

<svelte:window onkeydown={onGlobalKey} />

<header data-tauri-drag-region>
  <div class="left" data-tauri-drag-region>
    <a class="brand" href="/" aria-label="Clo, go to Farms" draggable="false">
      <Logo size={26} />
      <span>Clo</span>
    </a>
  </div>

  <div class={["search", { open }]}>
    <Search size={13} />
    <input
      bind:this={input}
      placeholder={open ? "Search pages, settings, accounts..." : "Search"}
      aria-label="Search pages, settings and accounts"
      bind:value={query}
      onfocus={() => (open = true)}
      onblur={() => setTimeout(() => (open = false), 120)}
      onkeydown={onKey}
    />
    {#if !open}<kbd>Ctrl K</kbd>{/if}
    {#if open && results.length}
      <ul class="pop">
        {#each results as r, i (r.href)}
          <li>
            <button class={{ on: i === index }} onmouseenter={() => (index = i)} onclick={() => go(r.href)}>
              <r.icon size={14} />
              <span class={{ secret: "secret" in r }}>{r.label}</span>
              {#if i === index}<CornerDownLeft size={12} class="enter" />{/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="right" data-tauri-drag-region>
    <div class="chips">
      {#if sync.on}
        <button class="chip cancel" title="Turn off Click Sync" onclick={() => switchSync(false)}><X size={11} /> Sync is on</button>
      {/if}
      {#if launcher.waiting.length + retrying()}
        <button class="chip cancel" title="Cancel every waiting launch and retry" onclick={() => cancelLaunches()}><X size={11} /> Cancel all {launcher.waiting.length + retrying()}</button>
      {/if}
      {#each launcher.waiting.length + retrying() ? chips.slice(0, 1) : chips as c (c.href)}
        <a href={c.href} class={["chip", { live: c.live }]}><i></i>{c.label}</a>
      {/each}
      <PrivacyButton compact />
    </div>
    <div class="controls">
      <button aria-label="Minimize" onclick={() => win.minimize()}><Minus size={14} /></button>
      <button aria-label="Maximize" onclick={() => win.toggleMaximize()}><Square size={11} /></button>
      <button aria-label="Close to tray" title="Close to tray" class="close" onclick={() => win.close()}><X size={15} /></button>
    </div>
  </div>
</header>

<style>
  header {
    position: relative;
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    height: 52px;
    padding: 0 0 0 16px;
  }

  .left {
    display: flex;
    align-items: center;
    height: 100%;
  }

  .brand {
    color: var(--text);
    text-decoration: none;
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .search {
    position: relative;
    display: flex;
    align-items: center;
    gap: 9px;
    width: 220px;
    height: 32px;
    padding: 0 10px 0 12px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid var(--line);
    color: var(--faint);
    transition:
      width 280ms var(--ease-out),
      background-color 200ms ease,
      border-color 200ms ease,
      box-shadow 200ms ease;
  }

  .search:hover {
    border-color: var(--line-strong);
  }

  .search.open {
    width: min(520px, 46vw);
    background: var(--field);
    border-color: var(--accent-line);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--text);
    font-size: 12px;
  }

  .search input::placeholder {
    color: var(--faint);
  }

  kbd {
    padding: 1px 6px;
    border: 1px solid var(--line);
    border-radius: 5px;
    font: 500 10px/16px inherit;
    color: var(--faint);
  }

  ul {
    position: absolute;
    top: 38px;
    left: 0;
    right: 0;
    z-index: 10;
    margin: 0;
    padding: 6px;
    list-style: none;
    border-radius: 12px;
    background: var(--popover);
    border: 1px solid var(--line-strong);
    box-shadow: 0 18px 40px rgba(0, 0, 0, 0.5);
    transform-origin: top center;
  }

  ul button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--muted);
    text-align: left;
  }

  ul button.on {
    background: var(--accent-soft);
    color: var(--text);
  }

  ul :global(.enter) {
    margin-left: auto;
    color: var(--accent);
  }

  .right {
    justify-self: end;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 100%;
  }

  .chips {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    padding: 0 9px;
    border-radius: 999px;
    border: 1px solid var(--line);
    color: var(--muted);
    font-size: 11px;
    text-decoration: none;
    white-space: nowrap;
  }

  .chip.cancel {
    border-color: rgba(245, 176, 65, 0.4);
    background: rgba(245, 176, 65, 0.1);
    color: var(--warn);
    font-family: inherit;
    cursor: pointer;
  }

  .chip i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--faint);
  }

  .chip.live i {
    background: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  @media (max-width: 1100px) {
    .chip:not(.live, .cancel) {
      display: none;
    }
  }

  .controls {
    display: flex;
    align-self: start;
  }

  .controls button {
    display: grid;
    place-items: center;
    width: 46px;
    height: 32px;
    border: 0;
    background: transparent;
    color: var(--muted);
  }

  @media (hover: hover) and (pointer: fine) {
    .controls button:hover {
      background: rgba(255, 255, 255, 0.08);
      color: var(--text);
    }

    .controls .close:hover {
      background: #c42b1c;
    }

    .chip:hover {
      color: var(--text);
      border-color: var(--line-strong);
    }
  }
</style>
