import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Hours = { from: number; to: number };
export type Farm = {
  id: number;
  name: string;
  accounts: number[];
  placeId: number | null;
  servers: string[];
  perServer: number | null;
  on: boolean;
  hours: Hours | null;
};
type Status = { farms: Farm[]; active: number[]; paused: number[]; hold: Record<string, number> };
export type Health = { userId: number; inGameSecs: number; drops: number };
export type Drop = { id: number; userId: number; at: number; reason: string };

export const farms = $state({
  list: [] as Farm[],
  active: [] as number[],
  paused: [] as number[],
  hold: {} as Record<string, number>,
  health: {} as Record<number, Health>,
  drops: [] as Drop[],
});

async function load() {
  const s = await invoke<Status>("farms_get");
  farms.list = s.farms;
  farms.active = s.active;
  farms.paused = s.paused;
  farms.hold = s.hold;
}

export async function loadHealth() {
  const [health, drops] = await Promise.all([invoke<Health[]>("history_health", { hours: 24 }), invoke<Drop[]>("history_drops")]);
  farms.health = Object.fromEntries(health.map((h) => [h.userId, h]));
  farms.drops = drops;
}

export async function saveFarms(list: Farm[]) {
  await invoke("farms_set", { list: $state.snapshot(list) });
  await load();
}

export const resumeAccounts = (ids: number[]) => invoke("farms_resume", { ids });

export function watchFarms() {
  load();
  return listen<{ type: string; area?: string }>("core://event", (e) => {
    if (e.payload.type === "settingsChanged" && e.payload.area?.startsWith("farm")) load();
  });
}

export function seatsOf(farm: Farm): { server: string | null; ids: number[] }[] {
  if (!farm.servers.length) return [{ server: null, ids: farm.accounts }];
  const size = farm.perServer ?? Math.max(1, Math.ceil(farm.accounts.length / farm.servers.length));
  const last = farm.servers.length - 1;
  return farm.servers
    .map((server, i) => ({ server, ids: farm.accounts.filter((_, n) => Math.min(Math.floor(n / size), last) === i) }))
    .filter((s) => s.ids.length);
}

export const clock = (minutes: number) => `${String(Math.floor(minutes / 60)).padStart(2, "0")}:${String(minutes % 60).padStart(2, "0")}`;
