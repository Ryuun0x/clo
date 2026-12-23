import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { games } from "../launcher/games.svelte";

export type LastOnline = { userId: number; at: number; online: boolean };
export type Session = { id: number; placeId: number | null; joinedAt: number; leftAt: number | null; ended: string | null };

export const history = $state({ last: {} as Record<number, LastOnline>, now: Date.now() / 1000, changes: 0 });

async function load() {
  const all = await invoke<LastOnline[]>("history_last");
  history.last = Object.fromEntries(all.map((l) => [l.userId, l]));
  history.now = Date.now() / 1000;
  history.changes++;
}

let pending: ReturnType<typeof setTimeout> | undefined;

export function watchHistory() {
  load();
  const tick = () => {
    if (!document.hidden) history.now = Date.now() / 1000;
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

export function lastOnline(userId: number) {
  const l = history.last[userId];
  if (!l) return "Not seen online yet";
  return l.online ? "Online now" : `Last online ${ago(l.at, history.now)}`;
}

export const placeName = (placeId: number | null) =>
  placeId === null ? "Roblox" : ([...games.favorites, ...games.recent].find((g) => g.placeId === placeId)?.name ?? `Place ${placeId}`);
