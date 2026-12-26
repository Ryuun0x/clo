<script lang="ts">
  import Row from "../Row.svelte";
  import Num from "../Num.svelte";
  import Toggle from "../Toggle.svelte";
  import { saveRecovery } from "../store.svelte";
  import { relauncher } from "../../relauncher/store.svelte";

  const r = $derived(relauncher.recovery);
</script>

<h2>Recovery</h2>
<p class="intro">Only for clients Clo launched. "Joined from another device" and bans never trigger a rejoin.</p>
<div class="card">
  <Row title="Auto-rejoin" text="Relaunches a client Roblox disconnects into the same place." more="Kicks, server shutdowns and lost connections count. The client goes back to the same place, and the same server when it still exists.">
    <Toggle label="Auto-rejoin" checked={r.autoRejoin} onchange={(on) => saveRecovery({ autoRejoin: on })} />
  </Row>
  <Row title="Reopen closed clients" text="Reopens a client that crashes or is closed by anything but Clo." more="It goes back to the same private server or place with the same settings, one client at a time. To close a client for good, close it from Clo.">
    <Toggle label="Reopen closed clients" checked={r.restartCrashed} onchange={(on) => saveRecovery({ restartCrashed: on })} />
  </Row>
  <Row title="Rejoin frozen clients" text="A client whose CloverBridge goes silent for a minute is closed and relaunched.">
    <Toggle label="Rejoin frozen clients" checked={r.rejoinFrozen} onchange={(on) => saveRecovery({ rejoinFrozen: on })} />
  </Row>
  <Row title="Rejoin clients stuck out of a server" text="Relaunches a client that hasn't reached a game 3 minutes after it started.">
    <Toggle label="Rejoin clients stuck out of a server" checked={r.rejoinStuck} onchange={(on) => saveRecovery({ rejoinStuck: on })} />
  </Row>
  <Row title="Give up after" text="Stops relaunching an account after this many tries within the time below. Five minutes in game resets the count.">
    <Num label="Give up after" unit="tries" min={1} max={20} value={r.maxTries} onchange={(v) => saveRecovery({ maxTries: v ?? 5 })} />
    <span class="unit">in</span>
    <Num label="Give up window" unit="min" min={1} max={240} value={r.giveUpWindowMin} onchange={(v) => saveRecovery({ giveUpWindowMin: v ?? 30 })} />
  </Row>
  <Row title="Restart clients every" text="Closes and relaunches each client after this long. Long runs use more and more memory.">
    <Num label="Restart clients every" unit="min" optional fallback={180} min={10} max={1440} value={r.restartEveryMin} onchange={(v) => saveRecovery({ restartEveryMin: v })} />
  </Row>
  <Row title="Close clients after" text="Ends each client's run after this long, without relaunching it.">
    <Num label="Close clients after" unit="min" optional fallback={120} min={10} max={10080} value={r.closeAfterMin} onchange={(v) => saveRecovery({ closeAfterMin: v })} />
  </Row>
  <Row title="Anti-AFK" text="Presses a key in each client while you're away from the PC, so games don't see it as idle." more="Waits until the mouse and keyboard are still for 5 seconds, then gives the focus back. The Farm setup always does this, at least every 9 minutes.">
    <Num label="Anti-AFK every" unit="min" optional fallback={15} min={1} max={19} value={r.antiAfkMin} onchange={(v) => saveRecovery({ antiAfkMin: v })} />
  </Row>
  <Row title="Keep the PC awake" text="Stops Windows sleeping while clients run. The screen can still turn off.">
    <Toggle label="Keep the PC awake" checked={r.keepAwake} onchange={(on) => saveRecovery({ keepAwake: on })} />
  </Row>
</div>
