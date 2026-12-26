<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import Row from "../Row.svelte";
  import Num from "../Num.svelte";
  import Toggle from "../Toggle.svelte";
  import { settings } from "../store.svelte";

  type Alerts = { connected: boolean; gaveUp: boolean; signedOut: boolean; drops: boolean; summaryHours: number | null };

  let alerts = $state<Alerts>();
  let link = $state("");

  const load = async () => (alerts = await invoke<Alerts>("alerts_get"));
  load();

  async function act(work: Promise<unknown>, done: string) {
    try {
      await work;
      settings.notice = done;
    } catch (err) {
      settings.notice = String(err);
    }
    await load();
  }

  const save = (change: Partial<Alerts>) => act(invoke("alerts_set", { alerts: { ...alerts, ...change } }), "Saved.");

  async function connect(e: SubmitEvent) {
    e.preventDefault();
    await act(invoke("alerts_webhook", { url: link }), "Webhook saved. Send a test to check it.");
    link = "";
  }
</script>

<h2>Alerts</h2>
<p class="intro">Clo posts to your own Discord channel. Messages include account names and aliases.</p>
{#if alerts}
  <div class="card">
    <Row title="Discord webhook" text={alerts.connected ? "Connected. The link is encrypted on this PC." : "In Discord: channel settings, Integrations, Webhooks, Copy Webhook URL."}>
      {#if alerts.connected}
        <button class="btn-ghost" onclick={() => act(invoke("alerts_test"), "Test sent.")}>Send test</button>
        <button class="btn-ghost danger" onclick={() => act(invoke("alerts_webhook", { url: null }), "Webhook removed.")}>Remove</button>
      {:else}
        <form onsubmit={connect}>
          <input class="field" type="password" autocomplete="off" aria-label="Discord webhook link" placeholder="Webhook link" bind:value={link} />
          <button class="btn-ghost" disabled={!link.trim()}>Save</button>
        </form>
      {/if}
    </Row>
    <Row title="Clo gives up on an account" text="Also when launching stops because accounts don't get into the game.">
      <Toggle label="Alert when Clo gives up" checked={alerts.gaveUp} onchange={(gaveUp) => save({ gaveUp })} />
    </Row>
    <Row title="An account is signed out" text="It needs you to sign in again.">
      <Toggle label="Alert when an account is signed out" checked={alerts.signedOut} onchange={(signedOut) => save({ signedOut })} />
    </Row>
    <Row title="Every drop" text="Each disconnect, crash or outside close.">
      <Toggle label="Alert on every drop" checked={alerts.drops} onchange={(drops) => save({ drops })} />
    </Row>
    <Row title="Farm summary every" text="How many accounts each running farm has open, and its drops.">
      <Num label="Farm summary every" unit="h" optional fallback={6} min={1} max={24} value={alerts.summaryHours} onchange={(summaryHours) => save({ summaryHours })} />
    </Row>
  </div>
{/if}

<style>
  form {
    display: flex;
    gap: 8px;
  }

  .field {
    width: 200px;
  }
</style>
