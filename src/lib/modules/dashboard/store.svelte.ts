import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Stat = { key: string; label: string; value: number; max: number | null; earns: boolean; time: boolean; icons: string[] };
export type Part = { name: string; note: string | null; color: string | null; icons: string[] };
export type Item = { name: string; count: number; rarity: string | null; color: string | null; note: string | null; icons: string[]; equipped: boolean; power: number | null; stars: number | null; detail: string | null; marks: Part[]; parts: Part[] };
export type Group = { name: string; items: Item[] };
export type Earned = { perHour: number | null; day: number };
export type GameState = { userId: number; placeId: number | null; at: number; title: string; stats: Stat[]; earned: Record<string, Earned> };
export type Pull = { id: number; userId: number; at: number; name: string; rarity: string | null; color: string | null; count: number; isNew: boolean; icons: string[]; source: string };
export type Owner = { userId: number; count: number; note: string | null; equipped: boolean };
export type Held = { name: string; rarity: string | null; color: string | null; icons: string[]; owners: Owner[] };
export type HeldGroup = { name: string; items: Held[] };
export type Gain = { key: string; hour: number; value: number };
export type Row = { state: GameState; live: boolean; name: string; stats: Map<string, Stat>; problems: string[] };
export type View = "overview" | "inventory" | "history";

const HIDDEN = new Set(["ore", "raidWins", "abyssWins", "crestTokens"]);
export const RARITIES = ["Divine", "Secret", "Limited", "Mythic", "Legendary", "Epic", "Rare", "Common"];
export const FINDS = "finds";

export const dashboard = $state({
  states: [] as GameState[],
  loaded: false,
  changes: 0,
  user: null as number | null,
  view: "overview" as View,
});

async function load() {
  const states = await invoke<GameState[]>("dashboard_overview");
  dashboard.states = states.map((s) => ({ ...s, stats: s.stats.filter((x) => !HIDDEN.has(x.key)) }));
  dashboard.loaded = true;
  dashboard.changes += 1;
}

export function watchDashboard(failed: (err: unknown) => void) {
  let pending: ReturnType<typeof setTimeout> | undefined;
  load().catch(failed);
  const stop = listen<{ type: string }>("core://event", (e) => {
    if (e.payload.type !== "accountReported" || pending) return;
    pending = setTimeout(() => {
      pending = undefined;
      load().catch(failed);
    }, 3000);
  });
  return () => {
    clearTimeout(pending);
    stop.then((f) => f());
  };
}

export const groupsOf = (userId: number) => invoke<Group[]>("dashboard_account", { userId });
export const inventoryOf = (title: string) => invoke<HeldGroup[]>("dashboard_inventory", { title });
export const gainsOf = (title: string, userId: number | null) => invoke<Gain[]>("dashboard_gains", { title, userId });
export const pullsOf = (userId: number | null, rarities: string[]) => invoke<Pull[]>("dashboard_pulls", { userId, rarities });

export const rank = (rarity: string | null) => (rarity && RARITIES.includes(rarity) ? RARITIES.indexOf(rarity) : RARITIES.length);
export const atLeast = (rarity: string) => RARITIES.slice(0, RARITIES.indexOf(rarity) + 1);

const short = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });
export const brief = (n: number) => (Math.abs(n) < 10_000 ? Math.round(n).toLocaleString("en") : short.format(n));
