<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { LayoutGrid, Minimize2, Maximize2 } from "@lucide/svelte";
  import Row from "../Row.svelte";
  import Num from "../Num.svelte";
  import Toggle from "../Toggle.svelte";
  import { settings } from "../store.svelte";
  import { arrangeWindows } from "../../launcher/store.svelte";
  import { segPill } from "../../../ui/segPill";

  type Area = { x: number; y: number; width: number; height: number };
  type Monitor = { id: string; primary: boolean; bounds: Area; work: Area };
  type Tiling = {
    mode: "fit" | "tiles";
    width: number;
    height: number;
    monitors: string[];
    onLaunch: boolean;
    includeOthers: boolean;
    snapBack: boolean;
    shrinkAway: boolean;
    follow: boolean;
    gap: number;
    showNames: boolean;
    tinyButton: boolean;
    minimizeInGame: boolean;
  };

  let tiling = $state<Tiling | null>(null);
  let monitors = $state<Monitor[]>([]);
  let busy = $state(false);

  const load = () =>
    invoke<{ tiling: Tiling; monitors: Monitor[] }>("windows_get").then((r) => {
      tiling = r.tiling;
      monitors = r.monitors;
    });
  load();

  const picked = (m: Monitor) => (tiling!.monitors.length ? tiling!.monitors.includes(m.id) : m.primary);

  async function save(change: Partial<Tiling>) {
    if (!tiling) return;
    const before = tiling;
    tiling = { ...tiling, ...change };
    try {
      await invoke("windows_set", { tiling });
      settings.notice = "Saved.";
    } catch (err) {
      tiling = before;
      settings.notice = String(err);
    }
  }

  function toggleMonitor(m: Monitor) {
    const current = monitors.filter(picked).map((x) => x.id);
    const next = picked(m) ? current.filter((id) => id !== m.id) : [...current, m.id];
    if (next.length === 0) {
      settings.notice = "Keep at least one monitor.";
      return;
    }
    save({ monitors: next });
  }

  async function act(run: () => Promise<string>) {
    busy = true;
    try {
      settings.notice = await run();
    } catch (err) {
      settings.notice = String(err);
    } finally {
      busy = false;
    }
  }

  async function show(on: boolean) {
    const n = await invoke<number>("windows_show", { show: on });
    return n ? `${on ? "Restored" : "Minimized"} ${n} Roblox window${n === 1 ? "" : "s"}.` : "No Roblox windows to change.";
  }

  const map = $derived.by(() => {
    if (!monitors.length) return { boxes: [], ratio: 1 };
    const left = Math.min(...monitors.map((m) => m.bounds.x));
    const top = Math.min(...monitors.map((m) => m.bounds.y));
    const right = Math.max(...monitors.map((m) => m.bounds.x + m.bounds.width));
    const bottom = Math.max(...monitors.map((m) => m.bounds.y + m.bounds.height));
    const w = right - left;
    const h = bottom - top;
    return {
      ratio: w / h,
      boxes: monitors.map((m, i) => ({
        m,
        n: i + 1,
        style: `left:${((m.bounds.x - left) / w) * 100}%;top:${((m.bounds.y - top) / h) * 100}%;width:${(m.bounds.width / w) * 100}%;height:${(m.bounds.height / h) * 100}%`,
      })),
    };
  });

  const fits = $derived.by(() => {
    if (!tiling || tiling.mode !== "tiles") return 0;
    const w = tiling.width + tiling.gap;
    const h = tiling.height + tiling.gap;
    return monitors.filter(picked).reduce((n, m) => n + Math.max(1, Math.floor(m.work.width / w)) * Math.max(1, Math.floor(m.work.height / h)), 0);
  });
</script>

<h2>Windows</h2>
{#if tiling}
  <div class="card">
    <div class="tools">
      <button class="btn-light" disabled={busy} onclick={() => act(arrangeWindows)}><LayoutGrid size={14} /> Arrange windows</button>
      <button class="btn-ghost" disabled={busy} onclick={() => act(() => show(false))}><Minimize2 size={14} /> Minimize all</button>
      <button class="btn-ghost" disabled={busy} onclick={() => act(() => show(true))}><Maximize2 size={14} /> Restore all</button>
    </div>

    <h3>Layout</h3>
    <Row title="Arrange style" text={tiling.mode === "fit" ? "Windows share each monitor in a grid, as big as they fit." : "Windows keep the size below and fill rows."}>
      <div class="seg small" {@attach segPill}>
        <button class={{ active: tiling.mode === "fit" }} onclick={() => save({ mode: "fit" })}>Fit screen</button>
        <button class={{ active: tiling.mode === "tiles" }} onclick={() => save({ mode: "tiles" })}>Small tiles</button>
      </div>
    </Row>
    {#if tiling.mode === "tiles"}
      <Row title="Tile size" text="Goes below Roblox's own minimum; windows keep their title bar." status={`${fits} window${fits === 1 ? "" : "s"} fit before they start to overlap`}>
        <Num label="Window width" unit="px" step={10} min={50} max={4000} value={tiling.width} onchange={(v) => save({ width: v ?? 480 })} />
        <span class="unit">×</span>
        <Num label="Window height" unit="px" step={10} min={50} max={4000} value={tiling.height} onchange={(v) => save({ height: v ?? 270 })} />
      </Row>
    {/if}

    <Row title="Gap" text="Space between windows.">
      <Num label="Gap between windows" unit="px" min={0} max={100} value={tiling.gap} onchange={(v) => save({ gap: v ?? 6 })} />
    </Row>

    <div class="monitors">
      <div class="text">
        <strong>Monitors</strong>
        <span>Click a screen to tile on it.</span>
      </div>
      <div class="map" style="aspect-ratio: {map.ratio}">
        {#each map.boxes as b (b.m.id)}
          <button class={["screen", { on: picked(b.m) }]} style={b.style} aria-pressed={picked(b.m)} aria-label={`Monitor ${b.n}, ${b.m.bounds.width} by ${b.m.bounds.height}${b.m.primary ? ", primary" : ""}`} onclick={() => toggleMonitor(b.m)}>
            <strong>{b.n}</strong>
            <small>{b.m.bounds.width}×{b.m.bounds.height}</small>
            {#if b.m.primary}<em>Primary</em>{/if}
          </button>
        {/each}
      </div>
    </div>

    <h3>On each window</h3>
    <Row title="Show names" text="Puts the alias, or the username, in the corner of each Roblox window.">
      <Toggle label="Show names" checked={tiling.showNames} onchange={(on) => save({ showNames: on })} />
    </Row>
    <Row title="Tiny button" text="Adds a button to each open window. Click it to switch between tiny and big.">
      <Toggle label="Tiny button" checked={tiling.tinyButton} onchange={(on) => save({ tinyButton: on })} />
    </Row>

    <h3>Automatic</h3>
    <Row title="Minimize in game" text="Uses the least CPU. A window you open goes back when you click away.">
      <Toggle label="Minimize in game" checked={tiling.minimizeInGame} onchange={(on) => save({ minimizeInGame: on })} />
    </Row>
    <Row title="Arrange on launch" text="Tiles again each time a launched client reaches a game.">
      <Toggle label="Arrange on launch" checked={tiling.onLaunch} onchange={(on) => save({ onLaunch: on })} />
    </Row>
    <Row title="Shrink when you click away" text="A small window you enlarge goes back to its size and spot when you click anything else.">
      <Toggle label="Shrink when you click away" checked={tiling.shrinkAway} onchange={(on) => save({ shrinkAway: on })} />
    </Row>
    <Row title="Snap back" text="A window you only moved goes back to its spot when you click anything else.">
      <Toggle label="Snap back" checked={tiling.snapBack} onchange={(on) => save({ snapBack: on })} />
    </Row>
    <Row title="Move together" text="Drag one window to another monitor and the rest follow it there.">
      <Toggle label="Move together" checked={tiling.follow} onchange={(on) => save({ follow: on }).then(load)} />
    </Row>
    <Row title="Include other Roblox windows" text="Also arranges Roblox clients Clo didn't launch.">
      <Toggle label="Include other Roblox windows" checked={tiling.includeOthers} onchange={(on) => save({ includeOthers: on })} />
    </Row>
  </div>
{/if}

<style>
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 14px 0 4px;
  }

  .monitors {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr);
    gap: 20px;
    align-items: center;
    padding: 14px 0;
    border-top: 1px solid var(--line);
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .text span {
    font-size: 12px;
    color: var(--muted);
  }

  .map {
    position: relative;
    width: 100%;
    max-height: 170px;
  }

  .screen {
    position: absolute;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    margin: 0;
    border: 1.5px solid var(--line);
    border-radius: 8px;
    background: var(--field);
    color: var(--muted);
    outline-offset: -4px;
    box-shadow: inset 0 0 0 3px var(--card);
    transition:
      background-color 200ms var(--ease-out),
      border-color 200ms var(--ease-out),
      color 200ms var(--ease-out),
      transform 160ms var(--ease-out);
  }

  .screen strong {
    font-size: 18px;
    font-weight: 700;
  }

  .screen small {
    font-size: 10px;
  }

  .screen em {
    font-style: normal;
    font-size: 9px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    opacity: 0.7;
  }

  .screen.on {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--text);
  }

  @media (hover: hover) and (pointer: fine) {
    .screen:hover:not(.on) {
      color: var(--text);
      border-color: rgba(255, 255, 255, 0.2);
    }
  }
</style>
