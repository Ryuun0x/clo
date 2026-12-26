import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type LaunchSummary = { launched: number; skipped: number; stopped: number; failed: string[] };

const SAVED = "launcher.target";

export type Picked = { placeId: number; name: string; icon: string | null };

export const target = $state<{ placeId: string; jobId: string; vip: string; game: Picked | null }>({
  placeId: "",
  jobId: "",
  vip: "",
  game: null,
  ...JSON.parse(localStorage.getItem(SAVED) ?? "{}"),
});

export const opensApp = () => !target.placeId.trim() && !target.jobId.trim() && !target.vip.trim();
export const launcher = $state({ running: [] as number[], waiting: [] as number[], busy: false });

async function load() {
  [launcher.running, launcher.waiting] = await Promise.all([invoke<number[]>("launcher_running"), invoke<number[]>("launcher_waiting")]);
}

export function watchLauncher() {
  load();
  return listen<{ type: string }>("core://event", (e) => {
    if (e.payload.type.startsWith("client")) load();
  });
}

export const cancelLaunches = () => invoke<number>("launches_cancel");

export async function launch(ids: number[]) {
  localStorage.setItem(SAVED, JSON.stringify(target));
  launcher.busy = true;
  try {
    const place = Number(target.placeId.trim());
    return await invoke<LaunchSummary>("launcher_launch", {
      ids,
      placeId: Number.isInteger(place) && place > 0 ? place : null,
      jobId: target.jobId || null,
      vip: target.vip || null,
    });
  } finally {
    launcher.busy = false;
  }
}

export type Arranged = { placed: number; leftOut: number; width: number; height: number; roalt: boolean };

export async function arrangeWindows() {
  const r = await invoke<Arranged>("windows_arrange");
  const s = (n: number) => (n === 1 ? "" : "s");
  const parts = [r.placed ? `Arranged ${r.placed} Roblox window${s(r.placed)} at ${r.width}×${r.height}` : "No Roblox windows launched by Clo to arrange"];
  if (r.roalt) parts.push("RoALT is open and puts windows back to its own size: close it while Clo arranges");
  if (r.leftOut) parts.push(`${r.leftOut} other${s(r.leftOut)} left alone (turn on Include other Roblox windows to tile them)`);
  return parts.join(". ") + ".";
}

export async function showWindows(show: boolean) {
  const n = await invoke<number>("windows_show", { show });
  return n ? `${show ? "Restored" : "Minimized"} ${n} Roblox window${n === 1 ? "" : "s"}.` : "No Roblox windows to change.";
}

export const closeClients = (ids: number[]) => invoke<number>("launcher_close", { ids });

export function describe(r: LaunchSummary) {
  const parts = [`Launched ${r.launched}`];
  if (r.stopped) parts.push(`${r.stopped} stopped`);
  if (r.skipped) parts.push(`${r.skipped} already running`);
  if (r.failed.length) parts.push(`${r.failed.length} failed: ${r.failed.join("; ")}`);
  return parts.join(", ");
}
