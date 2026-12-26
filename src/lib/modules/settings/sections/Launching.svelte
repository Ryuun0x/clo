<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import Row from "../Row.svelte";
  import Choice from "../Choice.svelte";
  import Num from "../Num.svelte";
  import Toggle from "../Toggle.svelte";
  import { settings, saveLaunch, type Launch } from "../store.svelte";

  const launch = $derived(settings.launch as Launch);
  type Status = { multiInstance: boolean; clients: number; player: string | null };
  let status = $state<Status | null>(null);
  invoke<Status>("launcher_status").then((s) => (status = s));

  const multiStatus = $derived(
    status && launch.multiInstance
      ? status.player
        ? `${status.player}: ${status.clients} client${status.clients === 1 ? "" : "s"} running`
        : "Roblox isn't installed"
      : "",
  );
</script>

<h2>Launching</h2>
<div class="card">
  <Row title="Multi-instance" text="Lets more than one Roblox client run at a time." status={multiStatus} more="Clo holds Roblox's single-instance lock while it runs. Turning this off lets go of it, so only one client can start.">
    <Toggle label="Multi-instance" checked={launch.multiInstance} onchange={(on) => saveLaunch({ multiInstance: on })} />
  </Row>
  <Row title="Protect each client's sign-in" text="Stops clients swapping sign-ins (error 773)." more="While clients run, Roblox's shared cookie file is locked against writes, so one client can't save its sign-in over another's.">
    <Toggle label="Protect each client's sign-in" checked={launch.protectSignIn} onchange={(on) => saveLaunch({ protectSignIn: on })} />
  </Row>
  <Row title="Launch delay" text="Wait between clients when launching several, so each one reads its settings.">
    <Num label="Launch delay" unit="s" min={0} max={120} value={launch.delaySecs} onchange={(v) => saveLaunch({ delaySecs: v ?? 0 })} />
  </Row>
  <Row title="Launch arguments" text="Extra words after each launch link. Most people leave this empty.">
    <input class="field args" spellcheck="false" placeholder="None" aria-label="Launch arguments" value={launch.args} onchange={(e) => saveLaunch({ args: e.currentTarget.value.trim() })} />
  </Row>
  <Row title="Keep MAIN out of select-all" text="Select all and Launch all skip the account marked MAIN.">
    <Toggle label="Keep MAIN out of select-all" checked={launch.keepMainOut} onchange={(on) => saveLaunch({ keepMainOut: on })} />
  </Row>
  <Row title="Mute clients at launch" text="Turns off each client's sound as it starts. Unmute one on the Clients page.">
    <Toggle label="Mute clients at launch" checked={launch.mute} onchange={(on) => saveLaunch({ mute: on })} />
  </Row>
  <Row title="Name Roblox windows" text="Titles each client window so you can tell them apart.">
    <Choice
      label="Name Roblox windows"
      options={[
        { value: "off", label: "Off" },
        { value: "alias", label: "Username (alias)" },
        { value: "displayName", label: "Display name" },
        { value: "username", label: "Username" },
      ]}
      value={launch.nameWindows}
      onpick={(v) => saveLaunch({ nameWindows: v as Launch["nameWindows"] })}
    />
  </Row>
</div>

<style>
  .args {
    width: 240px;
    height: 34px;
    padding: 0 12px;
    font-family: ui-monospace, Consolas, monospace;
  }
</style>
