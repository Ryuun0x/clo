<script lang="ts">
  import { Settings as Gear, Gauge, Rocket, Power, Globe, ShieldCheck, RotateCcw, LayoutGrid, Bell, Bot } from "@lucide/svelte";
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { settings, loadSettings } from "./store.svelte";
  import Performance from "./sections/Performance.svelte";
  import Launching from "./sections/Launching.svelte";
  import Recovery from "./sections/Recovery.svelte";
  import Windows from "./sections/Windows.svelte";
  import Alerts from "./sections/Alerts.svelte";
  import Claude from "./sections/Claude.svelte";
  import Stopping from "./sections/Stopping.svelte";
  import Security from "./sections/Security.svelte";
  import Proxies from "../proxies/Proxies.svelte";

  const tabs = [
    { id: "performance", label: "Performance", icon: Gauge, page: Performance },
    { id: "launching", label: "Launching", icon: Rocket, page: Launching },
    { id: "recovery", label: "Recovery", icon: RotateCcw, page: Recovery },
    { id: "windows", label: "Windows", icon: LayoutGrid, page: Windows },
    { id: "alerts", label: "Alerts", icon: Bell, page: Alerts },
    { id: "claude", label: "Claude", icon: Bot, page: Claude },
    { id: "stopping", label: "Stopping", icon: Power, page: Stopping },
    { id: "proxies", label: "Proxies", icon: Globe, page: Proxies },
    { id: "security", label: "Security", icon: ShieldCheck, page: Security },
  ];

  const current = $derived(tabs.find((t) => t.id === page.url.searchParams.get("tab")) ?? tabs[0]);
  let failed = $state("");

  loadSettings().catch((err) => (failed = String(err)));

  function open(id: string) {
    settings.notice = "";
    goto(`/settings?tab=${id}`, { replaceState: true });
  }
</script>

<section class="card page-head">
  <div class="icon-tile"><Gear size={20} /></div>
  <div class="title">
    <h1>Settings</h1>
    <p aria-live="polite">{failed || settings.notice || "Tune clients, and decide what happens when something goes wrong"}</p>
  </div>
</section>

<div class="layout">
  <nav class="tabs" aria-label="Settings sections">
    {#each tabs as t (t.id)}
      <button class={{ active: t.id === current.id }} aria-current={t.id === current.id ? "page" : undefined} onclick={() => open(t.id)}>
        <t.icon size={15} />
        {t.label}
      </button>
    {/each}
  </nav>

  {#if settings.perf && settings.launch && settings.stopping && settings.security}
    {#key current.id}
      <section class="pane">
        <current.page />
      </section>
    {/key}
  {/if}
</div>

<style>
  .layout {
    display: grid;
    grid-template-columns: 180px minmax(0, 1fr);
    gap: 20px;
    align-items: start;
  }

  .tabs {
    position: sticky;
    top: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .tabs button {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 36px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-sm, 10px);
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
    transition:
      background-color 150ms ease,
      color 150ms ease;
  }

  .tabs button.active {
    background: rgba(255, 255, 255, 0.06);
    color: var(--text);
  }

  @media (hover: hover) and (pointer: fine) {
    .tabs button:hover:not(.active) {
      background: rgba(255, 255, 255, 0.03);
      color: var(--text);
    }
  }
</style>
