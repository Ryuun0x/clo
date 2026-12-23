<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { Copy, RotateCcw } from "@lucide/svelte";
  import Row from "../Row.svelte";
  import Toggle from "../Toggle.svelte";
  import { settings } from "../store.svelte";

  let on = $state<boolean>();
  let busy = $state(false);

  const load = async () => (on = await invoke<boolean>("mcp_get"));
  load();

  async function act(work: () => Promise<unknown>, done: string) {
    busy = true;
    try {
      await work();
      settings.notice = done;
    } catch (err) {
      settings.notice = String(err);
    }
    await load();
    busy = false;
  }
</script>

<h2>Claude</h2>
<p class="intro">Claude can see your accounts, launch and close them, and change farms. It can't read cookies or remove accounts.</p>
{#if on !== undefined}
  <div class="card">
    <Row title="Let Claude run Clo" text="Only programs on this PC that have the key can connect.">
      <Toggle label="Let Claude run Clo" checked={on} onchange={(next) => act(() => invoke("mcp_set", { on: next }), next ? "On. Now copy the setup command." : "Off. Claude can't connect.")} />
    </Row>
    {#if on}
      <Row title="Setup command" text="Run it once in a terminal, then start a new Claude Code session. It holds the key, so keep it private.">
        <button class="btn-ghost" disabled={busy} onclick={() => act(() => invoke("mcp_copy"), "Copied. It leaves the clipboard in 2 minutes.")}><Copy size={13} /> Copy command</button>
      </Row>
      <Row title="New key" text="Disconnects everything that uses the old key.">
        <button class="btn-ghost" disabled={busy} onclick={() => act(() => invoke("mcp_new_key"), "New key made. Remove clo from Claude Code, then run the new setup command.")}><RotateCcw size={13} /> Make a new key</button>
      </Row>
    {/if}
  </div>
{/if}
