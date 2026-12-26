<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { Copy, ClipboardPaste, Download, Upload, Pencil, Plus, Trash2 } from "@lucide/svelte";
  import Row from "../Row.svelte";
  import Choice from "../Choice.svelte";
  import Num from "../Num.svelte";
  import Toggle from "../Toggle.svelte";
  import { settings, savePerf, shareCode, readShareCode, type Perf, type Preset, type Priority, type RenderMode } from "../store.svelte";
  import { accounts, labelOf } from "../../accounts/store.svelte";
  import { bridge } from "../../bridge/store.svelte";

  const perf = $derived(settings.perf as Perf);
  const preset = $derived<Preset>(perf.farm ? "farm" : perf.preset);
  const presets: { value: Preset; label: string; text: string }[] = [
    { value: "custom", label: "Custom", text: "Uses exactly the settings below." },
    { value: "balanced", label: "Balanced", text: "30 FPS, lowest graphics, low textures, a 50% CPU limit in the background and a trim every 15 minutes. Alts stay playable." },
    { value: "farm", label: "Farm", text: "10 FPS, lowest graphics and textures, no grass, Hide 3D, tiny windows, a fair CPU share and a 25% limit in the background, a trim every 15 minutes and Anti-AFK every 9. For AFK farming." },
  ];
  const lighter = $derived(perf.lighter);
  const fpsCaps = [null, 5, 10, 15, 20, 30, 60, 144, 240].map((v) => ({ value: v, label: v === null ? "Off" : String(v) }));
  const priorities: { value: Priority; label: string }[] = [
    { value: "normal", label: "Normal" },
    { value: "belowNormal", label: "Below normal" },
    { value: "idle", label: "Low" },
  ];
  const cpuLimits = [null, 50, 25, 10, 5].map((v) => ({ value: v, label: v === null ? "Off" : `${v}%` }));
  const main = $derived(accounts.find((a) => a.isMain));
  const measuring = $derived(bridge.hubs.filter((h) => h.fps !== null).length);

  const setLighter = (change: Partial<Perf["lighter"]>) => savePerf({ lighter: { ...lighter, ...change } });
  const setAdaptive = (change: Partial<Perf["adaptive"]>) => savePerf({ adaptive: { ...perf.adaptive, ...change } });
  const setTuner = (change: Partial<Perf["tuner"]>) => savePerf({ tuner: { ...perf.tuner, ...change } });

  let flagScope = $state<"global" | "account">("global");
  let editing = $state(false);
  let flagText = $state("");
  let flagAccount = $state<number | null>(null);

  async function openFlags() {
    editing = !editing;
    if (!editing) return;
    flagText = flagScope === "global" ? perf.customFlags : flagAccount ? await invoke<string>("fflags_account_get", { id: flagAccount }) : "";
  }

  async function pickFlagAccount(e: Event & { currentTarget: HTMLSelectElement }) {
    flagAccount = Number(e.currentTarget.value) || null;
    flagText = flagAccount ? await invoke<string>("fflags_account_get", { id: flagAccount }) : "";
  }

  async function saveFlags() {
    if (flagScope === "global") {
      await savePerf({ customFlags: flagText });
      return;
    }
    if (!flagAccount) return;
    try {
      const n = await invoke<number>("fflags_account_set", { id: flagAccount, text: flagText });
      settings.notice = `Saved ${n} FFlag${n === 1 ? "" : "s"} for this account.`;
    } catch (err) {
      settings.notice = String(err);
    }
  }

  let pasting = $state(false);
  let pasted = $state("");
  let fileInput = $state<HTMLInputElement>();

  async function copyShare() {
    await navigator.clipboard.writeText(shareCode(perf));
    settings.notice = "Share code copied. It has only performance settings.";
  }

  async function applyShared(text: string) {
    try {
      const incoming = readShareCode(text);
      await savePerf({ ...incoming, customFlags: incoming.customFlags ?? "" });
      pasting = false;
      pasted = "";
    } catch (err) {
      settings.notice = String(err);
    }
  }

  function saveFile() {
    const blob = new Blob([shareCode(perf)], { type: "text/plain" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = "clo-setup.txt";
    a.click();
    URL.revokeObjectURL(a.href);
  }

  async function loadFile(e: Event & { currentTarget: HTMLInputElement }) {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = "";
    if (file) await applyShared(await file.text());
  }

  let rulePlace = $state("");
  let ruleName = $state("");
  const running = $derived(
    [...new Set(bridge.hubs.map((h) => h.placeId).filter((p): p is number => !!p))].filter((p) => !perf.gameRules.some((r) => r.placeId === p)),
  );

  function addRule(placeId: number, name: string) {
    if (!placeId) return;
    savePerf({ gameRules: [...perf.gameRules, { placeId, name: name.trim() || `Game ${placeId}`, fpsCap: perf.fpsCap, hide3d: perf.hide3d }] });
    rulePlace = "";
    ruleName = "";
  }

  const setRule = (i: number, change: Partial<Perf["gameRules"][number]>) =>
    savePerf({ gameRules: perf.gameRules.map((r, j) => (j === i ? { ...r, ...change } : r)) });
</script>

<h2>Performance</h2>
<p class="intro">Applies to alts Clo launches. <strong>MAIN</strong> and <strong>Full quality</strong> accounts always run at their best.</p>

<div class="card">
  <Row title="Setup" text={presets.find((p) => p.value === preset)?.text ?? ""} status={preset !== "custom" ? "Overrides the settings below" : ""} more="Balanced and Farm only lower things: a lower value you set below is kept. Switch back to Custom for your own settings. FPS and graphics apply when each alt next launches.">
    <Choice label="Setup" options={presets} value={preset} onpick={(v) => savePerf({ preset: v as Preset, farm: false })} />
  </Row>
</div>

<div class="card">
  <h3>Graphics</h3>
  <Row title="FPS cap" text="Lower FPS leaves CPU and GPU for more clients." more="Written to Roblox's settings before each alt starts, so it works without an executor. CloverBridge also applies it right away in running clients.">
    <Choice label="FPS cap" mono options={fpsCaps} value={perf.fpsCap} onpick={(v) => savePerf({ fpsCap: v })} />
  </Row>
  <Row title="Lowest graphics" text="Saves a lot of GPU and CPU with many clients." more="Sets Roblox's graphics quality to its lowest level before each launch. Your own setting is put back when a MAIN or Full quality account launches.">
    <Toggle label="Lowest graphics" checked={perf.lowestGraphics} onchange={(on) => savePerf({ lowestGraphics: on })} />
  </Row>
  <Row open={lighter.enabled} title="Lighter rendering" text="Turns on the graphics flags below. Uses much less GPU memory." more="Written to Roblox's ClientAppSettings.json just before each alt starts, on top of any flags you already have. Skipped when Fishstrap or Bloxstrap manages the flags. Roblox only accepts flags on its allowed list.">
    <Toggle label="Lighter rendering" checked={lighter.enabled} onchange={(on) => setLighter({ enabled: on })} />
    {#snippet sub()}
      {#if lighter.enabled}
        <Row title="Anti-aliasing (MSAA)" text="Lower is faster, but edges look jagged.">
          <select class="field pick" aria-label="Anti-aliasing" value={String(lighter.msaa)} onchange={(e) => setLighter({ msaa: e.currentTarget.value === "null" ? null : Number(e.currentTarget.value) })}>
            <option value="null">Roblox default</option>
            <option value="0">Off</option>
            <option value="1">x1</option>
            <option value="2">x2</option>
            <option value="4">x4</option>
          </select>
        </Row>
        <Row title="Texture quality" text="Lowest uses the least GPU memory.">
          <select class="field pick" aria-label="Texture quality" value={String(lighter.texture)} onchange={(e) => setLighter({ texture: e.currentTarget.value === "null" ? null : Number(e.currentTarget.value) })}>
            <option value="null">Roblox default</option>
            <option value="0">Lowest</option>
            <option value="1">Low</option>
            <option value="2">Medium</option>
            <option value="3">High</option>
          </select>
        </Row>
        <Row title="Rendering mode" text="Change it only if you get artifacts or crashes. Roblox may ignore Vulkan and OpenGL.">
          <select class="field pick" aria-label="Rendering mode" value={lighter.renderMode} onchange={(e) => setLighter({ renderMode: e.currentTarget.value as RenderMode })}>
            <option value="default">Roblox default</option>
            <option value="d3d11">Direct3D 11</option>
            <option value="vulkan">Vulkan</option>
            <option value="openGl">OpenGL</option>
          </select>
        </Row>
        <p class="label strip">Strip visuals</p>
        <Row title="Gray sky" text="Replaces the skybox with flat gray.">
          <Toggle label="Gray sky" checked={lighter.graySky} onchange={(on) => setLighter({ graySky: on })} />
        </Row>
        <Row title="No grass" text="Removes rendered grass.">
          <Toggle label="No grass" checked={lighter.noGrass} onchange={(on) => setLighter({ noGrass: on })} />
        </Row>
        <Row title="Lowest render quality" text="Forces Roblox's lowest internal quality level.">
          <Toggle label="Lowest render quality" checked={lighter.lowestRender} onchange={(on) => setLighter({ lowestRender: on })} />
        </Row>
        <Row title="Pause lighting updates" text="Stops Roblox updating its voxel lighting, so lighting can look wrong.">
          <Toggle label="Pause lighting updates" checked={lighter.pauseLighting} onchange={(on) => setLighter({ pauseLighting: on })} />
        </Row>
      {/if}
    {/snippet}
  </Row>
  <Row title="Hide 3D" text="Stops drawing the game world, right away." more="Needs CloverBridge running in the game. The 3D view comes back when CloverBridge disconnects.">
    <Toggle label="Hide 3D" checked={perf.hide3d} onchange={(on) => savePerf({ hide3d: on })} />
  </Row>
  <Row open={editing} title="Custom FFlags" text="Your own FastFlags, written to Roblox as each client starts." more="Global flags go to every alt. Per-account flags go to that account only, MAIN included, and win over global ones.">
    <Choice label="FFlag scope" options={[{ value: "global", label: "Global" }, { value: "account", label: "Per account" }]} value={flagScope} onpick={(v) => { flagScope = v as "global" | "account"; editing = false; }} />
    <button class="btn-ghost" onclick={openFlags}><Pencil size={13} /> {editing ? "Close" : "Edit"}</button>
    {#snippet sub()}
      {#if editing}
        <div class="editor">
          {#if flagScope === "account"}
            <select class="field" aria-label="Account" value={String(flagAccount ?? "")} onchange={pickFlagAccount}>
              <option value="">Pick an account...</option>
              {#each accounts as a (a.id)}<option value={String(a.id)}>{labelOf(a)}</option>{/each}
            </select>
          {/if}
          <textarea class="field mono" spellcheck="false" rows="7" placeholder={'{\n  "FFlagDebugSkyGray": "True"\n}'} bind:value={flagText}></textarea>
          <button class="btn-light" disabled={flagScope === "account" && !flagAccount} onclick={saveFlags}>Save FFlags</button>
        </div>
      {/if}
    {/snippet}
  </Row>
  <Row title="Start clients tiny" text="Each new alt shrinks to a small window once it reaches a game. MAIN and Full quality keep their size.">
    <Toggle label="Start clients tiny" checked={perf.startTiny} onchange={(on) => savePerf({ startTiny: on })} />
  </Row>
</div>

<div class="card">
  <h3>CPU and memory</h3>
  <Row open={perf.tuner.mode !== "off"} title="Tuner" text="Keeps MAIN smooth by holding back the alts." status={perf.tuner.mode !== "off" ? (main ? `Watching ${main.name}` : "Mark an account as MAIN on the Accounts page") : ""} more="It learns MAIN's usual frame rate from CloverBridge. Watch only reports when MAIN drops; Auto lowers the alts' CPU share until MAIN recovers, then gives it back.">
    <Choice label="Tuner" options={[{ value: "off", label: "Off" }, { value: "watch", label: "Watch" }, { value: "auto", label: "Auto" }]} value={perf.tuner.mode} onpick={(v) => setTuner({ mode: v as Perf["tuner"]["mode"] })} />
    {#snippet sub()}
      {#if perf.tuner.mode !== "off"}
        <Row title="Aim" text="How close to its usual frame rate MAIN must stay.">
          <Choice label="Aim" options={[{ value: "strict", label: "Strict" }, { value: "balanced", label: "Balanced" }, { value: "relaxed", label: "Relaxed" }]} value={perf.tuner.aim} onpick={(v) => setTuner({ aim: v as Perf["tuner"]["aim"] })} />
        </Row>
        <Row title="Forget what it learned" text="Clears MAIN's usual frame rate. The Tuner learns it again within a minute of play.">
          <button class="btn-ghost" onclick={() => invoke("tuner_forget").then(() => (settings.notice = "The Tuner starts over."))}>Forget...</button>
        </Row>
      {/if}
    {/snippet}
  </Row>
  <Row open={perf.adaptive.enabled} title="Adaptive limits" text="Limits alts that aren't in front.">
    <Toggle label="Adaptive limits" checked={perf.adaptive.enabled} onchange={(on) => setAdaptive({ enabled: on })} />
    {#snippet sub()}
      {#if perf.adaptive.enabled}
        <p class="label strip">In the background</p>
        <Row title="CPU limit" text="Share of the whole CPU each background alt may use.">
          <Choice label="CPU limit" mono options={cpuLimits} value={perf.adaptive.cpuLimit} onpick={(v) => setAdaptive({ cpuLimit: v })} />
        </Row>
        <Row title="Efficiency mode" text="Runs background alts on slower, cooler cores.">
          <Toggle label="Background efficiency mode" checked={perf.adaptive.efficiency} onchange={(on) => setAdaptive({ efficiency: on })} />
        </Row>
      {/if}
    {/snippet}
  </Row>
  <Row title="Fair CPU cap" text="Each alt's cap shrinks as more run." more="The alts share 75% of the CPU evenly, so your PC keeps some for itself. Works together with the Tuner.">
    <Toggle label="Fair CPU cap" checked={perf.fairCpuCap} onchange={(on) => savePerf({ fairCpuCap: on })} />
  </Row>
  <Row title="Load shield" text="Other alts slow down while one loads." more="While an alt is still joining, the others get half their usual CPU share so it loads faster.">
    <Toggle label="Load shield" checked={perf.loadShield} onchange={(on) => savePerf({ loadShield: on })} />
  </Row>
  <Row title="Spread clients over CPU cores" text="Gives each alt its own group of cores.">
    <Toggle label="Spread clients over CPU cores" checked={perf.spreadCores} onchange={(on) => savePerf({ spreadCores: on })} />
  </Row>
  <Row title="CPU priority" text="Lower priority keeps your PC responsive while alts run.">
    <Choice label="CPU priority" options={priorities} value={perf.priority} onpick={(v) => savePerf({ priority: v })} />
  </Row>
  <Row title="Efficiency mode" text="Lets Windows run every alt on slower, cooler cores.">
    <Toggle label="Efficiency mode" checked={perf.efficiency} onchange={(on) => savePerf({ efficiency: on })} />
  </Row>
  <Row title="Background alts give way" text="Alts that aren't in front get low memory, GPU and disk priority." more="Windows takes their memory first only when RAM runs short, and the window in front gets the GPU and disk first. An alt gets normal priority back when you click on it.">
    <Toggle label="Background alts give way" checked={perf.giveWay} onchange={(on) => savePerf({ giveWay: on })} />
  </Row>
  <Row title="Trim background alts" text="Hands back RAM each alt isn't using, every 15 minutes, or sooner if it grows." more="One alt at a time, starting 2 minutes after it joins. No fixed limit, so an alt takes back what it needs. The window in front is left alone.">
    <Toggle label="Trim background alts" checked={perf.smartTrim} onchange={(on) => savePerf({ smartTrim: on })} />
  </Row>
  <Row title="Throttle on high memory" text="Slows an alt down past this size.">
    <Num label="Throttle on high memory" unit="MB" optional fallback={2500} min={500} max={16000} value={perf.throttleMb} onchange={(v) => savePerf({ throttleMb: v })} />
  </Row>
  <Row title="Restart on high memory" text="Closes and relaunches an alt past this size.">
    <Num label="Restart on high memory" unit="MB" optional fallback={4000} min={500} max={16000} value={perf.restartMb} onchange={(v) => savePerf({ restartMb: v })} />
  </Row>
  <Row title="Close the newest alt on high PC memory" text="Closes the newest alt while PC memory stays this full.">
    <Num label="Close the newest alt on high PC memory" unit="%" optional fallback={90} min={50} max={98} value={perf.pcMemoryPct} onchange={(v) => savePerf({ pcMemoryPct: v })} />
  </Row>
</div>

<div class="card">
  <h3>Frame timing</h3>
  <Row title="Frame timing" text="Shows each client's FPS and 1% low on the Accounts page. Needs CloverBridge." status={perf.frameTiming ? `Measuring ${measuring} client${measuring === 1 ? "" : "s"}` : ""}>
    <Toggle label="Frame timing" checked={perf.frameTiming} onchange={(on) => savePerf({ frameTiming: on })} />
  </Row>
</div>

<div class="card">
  <h3>Share your setup</h3>
  <p class="note">Only performance settings travel: no accounts, cookies, proxies or hotkeys.</p>
  <div class="actions">
    <button class="btn-light" onclick={copyShare}><Copy size={13} /> Copy share code</button>
    <button class="btn-ghost" onclick={() => (pasting = !pasting)}><ClipboardPaste size={13} /> Paste share code...</button>
    <button class="btn-ghost" onclick={saveFile}><Download size={13} /> Save to file...</button>
    <button class="btn-ghost" onclick={() => fileInput?.click()}><Upload size={13} /> Load from file...</button>
    <input type="file" accept=".txt" hidden bind:this={fileInput} onchange={loadFile} />
  </div>
  {#if pasting}
    <div class="paste pop">
      <input class="field" placeholder="CLOVER1:..." bind:value={pasted} />
      <button class="btn-light" disabled={!pasted.trim()} onclick={() => applyShared(pasted)}>Apply</button>
    </div>
  {/if}
</div>

<div class="card">
  <h3>Game rules</h3>
  <p class="note">Alts in one of these games use its FPS cap and Hide 3D instead of the ones above. Needs CloverBridge.</p>
  {#each perf.gameRules as rule, i (rule.placeId)}
    <div class="rule">
      <div class="who"><strong>{rule.name}</strong><span>{rule.placeId}</span></div>
      <select class="field pick" aria-label="FPS cap for {rule.name}" value={String(rule.fpsCap)} onchange={(e) => setRule(i, { fpsCap: e.currentTarget.value === "null" ? null : Number(e.currentTarget.value) })}>
        {#each fpsCaps as c (c.label)}<option value={String(c.value)}>{c.value === null ? "No cap" : `${c.label} FPS`}</option>{/each}
      </select>
      <label class="inline"><Toggle label="Hide 3D in {rule.name}" checked={rule.hide3d} onchange={(on) => setRule(i, { hide3d: on })} /> Hide 3D</label>
      <button class="btn-ghost icon" aria-label="Remove {rule.name}" onclick={() => savePerf({ gameRules: perf.gameRules.filter((_, j) => j !== i) })}><Trash2 size={13} /></button>
    </div>
  {:else}
    <p class="rules-empty">No game rules yet.</p>
  {/each}
  <div class="rule-add">
    <input class="field" inputmode="numeric" placeholder="Place ID" bind:value={rulePlace} />
    <input class="field" placeholder="Name (optional)" bind:value={ruleName} />
    <button class="btn-light" disabled={!Number(rulePlace)} onclick={() => addRule(Number(rulePlace), ruleName)}><Plus size={13} /> Add</button>
  </div>
  {#if running.length}
    <div class="chips">
      <span>In a game now:</span>
      {#each running as place (place)}<button class="btn-ghost" onclick={() => addRule(place, "")}><Plus size={12} /> {place}</button>{/each}
    </div>
  {/if}
</div>
