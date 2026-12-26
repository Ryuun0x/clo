import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { games } from "../launcher/games.svelte";

export type LastOnline = { userId: number; at: number; online: boolean };
export type Seen = { userId: number; at: number; online: boolean; inGame: boolean; jobId: string | null };
export type Session = { id: number; placeId: number | null; joinedAt: number; leftAt: number | null; ended: string | null };

export const history = $state({ last: {} as Record<number, LastOnline>, now: Date.now() / 1000, changes: 0, seen: {} as Record<number, Seen>, seenAt: 0 });

async function load() {
  const all = await invoke<LastOnline[]>("history_last");
  history.last = Object.fromEntries(all.map((l) => [l.userId, l]));
  history.now = Date.now() / 1000;
  history.changes++;
}

const JUST_LEFT = 180;
const STALE = 360;
let asking = false;

async function look() {
  if (asking || document.hidden || Date.now() / 1000 - history.seenAt < 100) return;
  asking = true;
  try {
    const skip = Object.values(history.last).filter((l) => l.online).map((l) => l.userId);
    const all = await invoke<Seen[]>("accounts_presence", { skip });
    history.seen = Object.fromEntries(all.map((s) => [s.userId, s]));
    history.now = history.seenAt = Date.now() / 1000;
  } catch {
  } finally {
    asking = false;
  }
}

export const onlineNow = async () => new Set((await invoke<Seen[]>("accounts_presence", { skip: [] })).filter((s) => s.online).map((s) => s.userId));

let pending: ReturnType<typeof setTimeout> | undefined;

export function watchHistory() {
  load().finally(look);
  const tick = () => {
    if (document.hidden) return;
    history.now = Date.now() / 1000;
    look();
  };
  const clock = setInterval(tick, 60_000);
  document.addEventListener("visibilitychange", tick);
  return listen<{ type: string }>("core://event", (e) => {
    if (!e.payload.type.startsWith("client") || e.payload.type === "clientFrames") return;
    clearTimeout(pending);
    pending = setTimeout(load, 400);
  }).then((stop) => () => {
    clearInterval(clock);
    document.removeEventListener("visibilitychange", tick);
    stop();
  });
}

export const sessionsOf = (userId: number) => invoke<Session[]>("history_sessions", { userId });

export function ago(at: number, now: number) {
  const secs = Math.max(0, now - at);
  if (secs < 60) return "just now";
  if (secs < 3600) return `${Math.floor(secs / 60)}m ago`;
  if (secs < 86400) return `${Math.floor(secs / 3600)}h ago`;
  if (secs < 30 * 86400) return `${Math.floor(secs / 86400)}d ago`;
  return new Date(at * 1000).toLocaleDateString();
}

export function lasted(secs: number) {
  const mins = Math.max(0, Math.round(secs / 60));
  if (mins < 1) return "under a minute";
  return mins < 60 ? `${mins}m` : `${Math.floor(mins / 60)}h ${mins % 60}m`;
}

export function elsewhere(userId: number) {
  const s = history.seen[userId];
  const l = history.last[userId];
  if (!s?.online || l?.online || history.now - history.seenAt > STALE) return;
  return l && s.at - l.at < JUST_LEFT ? undefined : s;
}

export const isOnline = (userId: number) => !!history.last[userId]?.online || !!elsewhere(userId);

export function lastOnline(userId: number) {
  if (isOnline(userId)) return "Online now";
  const at = Math.max(history.last[userId]?.at ?? 0, history.seen[userId]?.at ?? 0);
  return at ? `Last online ${ago(at, history.now)}` : "Not seen online yet";
}

export const placeName = (placeId: number | null) =>
  placeId === null ? "Roblox" : ([...games.favorites, ...games.recent].find((g) => g.placeId === placeId)?.name ?? `Place ${placeId}`);
