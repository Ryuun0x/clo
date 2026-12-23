import { invoke } from "@tauri-apps/api/core";
import { relauncher } from "../relauncher/store.svelte";

export type Priority = "normal" | "belowNormal" | "idle";
export type RenderMode = "default" | "d3d11" | "vulkan" | "openGl";
export type GameRule = { placeId: number; name: string; fpsCap: number | null; hide3d: boolean };
export type Preset = "custom" | "balanced" | "farm";
export type Perf = {
  preset: Preset;
  farm: boolean;
  fpsCap: number | null;
  lowestGraphics: boolean;
  priority: Priority;
  efficiency: boolean;
  hide3d: boolean;
  giveWay: boolean;
  smartTrim: boolean;
  lighter: {
    enabled: boolean;
    msaa: number | null;
    texture: number | null;
    renderMode: RenderMode;
    graySky: boolean;
    noGrass: boolean;
    lowestRender: boolean;
    pauseLighting: boolean;
  };
  customFlags: string;
  startTiny: boolean;
  tuner: { mode: "off" | "watch" | "auto"; aim: "strict" | "balanced" | "relaxed" };
  adaptive: { enabled: boolean; cpuLimit: number | null; efficiency: boolean };
  fairCpuCap: boolean;
  loadShield: boolean;
  spreadCores: boolean;
  throttleMb: number | null;
  restartMb: number | null;
  pcMemoryPct: number | null;
  frameTiming: boolean;
  gameRules: GameRule[];
};
export type Launch = {
  delaySecs: number;
  args: string;
  multiInstance: boolean;
  protectSignIn: boolean;
  keepMainOut: boolean;
  nameWindows: "off" | "alias" | "displayName" | "username";
  closeGraceSecs: number;
  mute: boolean;
};
export type Recovery = {
  autoRejoin: boolean;
  rejoinFrozen: boolean;
  restartCrashed: boolean;
  maxTries: number;
  giveUpWindowMin: number;
  restartEveryMin: number | null;
  rejoinStuck: boolean;
  closeAfterMin: number | null;
  antiAfkMin: number | null;
  keepAwake: boolean;
};
export type Stopping = { panicHotkey: string | null; closeAllAtMs: number | null; shutdownAtMs: number | null };
export type Security = { clearClipboardSecs: number; watchSignIns: boolean };

export const settings = $state({
  perf: null as Perf | null,
  launch: null as Launch | null,
  stopping: null as Stopping | null,
  security: null as Security | null,
  notice: "",
});

export async function loadSettings() {
  const [perf, launch, stopping, security] = await Promise.all([
    invoke<Perf>("performance_get"),
    invoke<Launch>("launch_settings_get"),
    invoke<Stopping>("stopping_get"),
    invoke<Security>("security_get"),
  ]);
  Object.assign(settings, { perf, launch, stopping, security });
}

async function save<T extends object>(
  key: "perf" | "launch" | "stopping" | "security",
  command: string,
  arg: string,
  change: Partial<T>,
  done: (result: unknown) => string = () => "Saved.",
) {
  const before = settings[key] as T | null;
  if (!before) return;
  const next = { ...before, ...change };
  (settings[key] as T) = next;
  try {
    settings.notice = done(await invoke(command, { [arg]: next }));
  } catch (err) {
    (settings[key] as T) = before;
    settings.notice = String(err);
  }
}

export const savePerf = (change: Partial<Perf>) =>
  save<Perf>("perf", "performance_set", "perf", change, (n) => {
    const count = n as number;
    return count ? "Saved. CPU and memory limits apply now; FPS and graphics apply when each alt next launches." : "Saved.";
  });
export const saveLaunch = (change: Partial<Launch>) => save<Launch>("launch", "launch_settings_set", "settings", change);
export const saveStopping = (change: Partial<Stopping>) => save<Stopping>("stopping", "stopping_set", "stopping", change);
export const saveSecurity = (change: Partial<Security>) => save<Security>("security", "security_set", "security", change);

export async function saveRecovery(change: Partial<Recovery>) {
  const before = relauncher.recovery;
  relauncher.recovery = { ...before, ...change };
  try {
    await invoke("recovery_set", { recovery: relauncher.recovery });
    settings.notice = "Saved.";
  } catch (err) {
    relauncher.recovery = before;
    settings.notice = String(err);
  }
}

const SHARE_PREFIX = "CLOVER1:";

export function shareCode(perf: Perf) {
  const bytes = new TextEncoder().encode(JSON.stringify(perf));
  return SHARE_PREFIX + btoa(String.fromCharCode(...bytes));
}

export function readShareCode(code: string): Perf {
  const text = code.trim();
  if (!text.startsWith(SHARE_PREFIX)) throw new Error("That isn't a Clo share code");
  const binary = atob(text.slice(SHARE_PREFIX.length));
  return JSON.parse(new TextDecoder().decode(Uint8Array.from(binary, (c) => c.charCodeAt(0))));
}
