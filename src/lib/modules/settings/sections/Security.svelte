<script lang="ts">
  import Row from "../Row.svelte";
  import Num from "../Num.svelte";
  import Toggle from "../Toggle.svelte";
  import { settings, saveSecurity, type Security } from "../store.svelte";

  const security = $derived(settings.security as Security);
</script>

<h2>Security</h2>
<div class="card">
  <Row title="Cookie encryption" text="Cookies and proxy passwords are encrypted to your Windows account. Another Windows user, or a copy of the file on another PC, can't read them." status="Windows account" />
  <Row title="Clear clipboard after copying a cookie" text="Empties the clipboard this long after Copy cookie, unless you copied something else since.">
    <Num label="Clear clipboard after" unit="s" min={5} max={600} value={security.clearClipboardSecs} onchange={(v) => saveSecurity({ clearClipboardSecs: v ?? 30 })} />
  </Row>
  <Row title="Watch sign-ins" text="Checks every account's cookie every 6 hours and marks the ones Roblox signed out.">
    <Toggle label="Watch sign-ins" checked={security.watchSignIns} onchange={(on) => saveSecurity({ watchSignIns: on })} />
  </Row>
  <Row title="Hub bridge" text="CloverBridge connects to 127.0.0.1:47621, which only this PC can reach. Web pages are refused." />
</div>
