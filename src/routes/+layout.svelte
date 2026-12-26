<script lang="ts">
  import "@fontsource-variable/inter";
  import "../app.css";
  import Titlebar from "#lib/shell/Titlebar.svelte";
  import Rail from "#lib/shell/Rail.svelte";
  import { onMount } from "svelte";
  import Confirm from "../lib/ui/Confirm.svelte";
  import Tips from "../lib/ui/Tips.svelte";
  import { applyPrivacy } from "../lib/ui/privacy.svelte";
  import { page } from "$app/state";
  import { watchAccounts } from "../lib/modules/accounts/store.svelte";
  import { watchHistory } from "../lib/modules/accounts/history.svelte";
  import { watchLauncher } from "../lib/modules/launcher/store.svelte";
  import { watchGames } from "../lib/modules/launcher/games.svelte";
  import { watchClients } from "../lib/modules/watcher/store.svelte";
  import { watchRelauncher } from "../lib/modules/relauncher/store.svelte";
  import { watchLinks } from "../lib/modules/launcher/links.svelte";
  import { watchFarms } from "../lib/modules/farms/store.svelte";
  import { watchProxies } from "../lib/modules/proxies/store.svelte";
  import { watchBridge } from "../lib/modules/bridge/store.svelte";
  import { watchSync } from "../lib/modules/sync/store.svelte";

  let { children } = $props();

  function noBrowserMenu(e: MouseEvent) {
    if (!(e.target as Element).closest("input, textarea")) e.preventDefault();
  }

  onMount(() => {
    applyPrivacy();
    const stops = [watchAccounts(), watchLauncher(), watchClients(), watchRelauncher(), watchProxies(), watchBridge(), watchGames(), watchHistory(), watchFarms(), watchLinks(), watchSync()];
    return () => stops.forEach((s) => s.then((f) => f()));
  });
</script>

<svelte:window oncontextmenu={noBrowserMenu} />

<div class="app">
  <Titlebar />
  <div class="body">
    <Rail />
    <main>
      {#key page.url.pathname}
        <div class="page">{@render children()}</div>
      {/key}
    </main>
  </div>
</div>
<Confirm />
<Tips />

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100vh;
  }

  .body {
    flex: 1;
    display: flex;
    gap: 14px;
    min-height: 0;
    padding: 4px 12px 12px;
  }

  main {
    flex: 1;
    min-width: 0;
    overflow-x: hidden;
    overflow-y: auto;
  }

  .page {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-height: 100%;
  }
</style>
