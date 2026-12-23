import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Recovery } from "../settings/store.svelte";

type UserStatus = { attempt: number; atMs: number | null; gaveUp: boolean };
type Status = { recovery: Recovery; users: Record<string, UserStatus> };

export const relauncher = $state({
  recovery: {
    autoRejoin: true,
    rejoinFrozen: true,
    restartCrashed: true,
    maxTries: 5,
    giveUpWindowMin: 30,
    restartEveryMin: null,
    rejoinStuck: false,
    closeAfterMin: null,
    antiAfkMin: null,
    keepAwake: false,
  } as Recovery,
  users: {} as Record<string, UserStatus>,
  now: Date.now(),
});

let ticker: ReturnType<typeof setInterval> | undefined;
function tick() {
  const waiting = Object.values(relauncher.users).some((u) => u.atMs);
  if (waiting && !ticker) ticker = setInterval(() => (relauncher.now = Date.now()), 1000);
  if (!waiting && ticker) ticker = clearInterval(ticker) as undefined;
  relauncher.now = Date.now();
}

async function load() {
  const s = await invoke<Status>("relauncher_status");
  relauncher.recovery = s.recovery;
  relauncher.users = s.users;
  tick();
}

export async function setAutoRejoin(autoRejoin: boolean) {
  const next = { ...relauncher.recovery, autoRejoin, restartCrashed: autoRejoin };
  await invoke("recovery_set", { recovery: next });
  relauncher.recovery = next;
}

export function watchRelauncher() {
  load();
  return listen<{ type: string }>("core://event", (e) => {
    const t = e.payload.type;
    if (t.startsWith("relaunch") || t.startsWith("client") || t === "settingsChanged") load();
  });
}

export const retrying = () => Object.values(relauncher.users).filter((u) => u.atMs && !u.gaveUp).length;

export function rejoinLabel(userId: number) {
  const u = relauncher.users[userId];
  if (!u) return null;
  if (u.gaveUp) return { text: "Gave up", title: `Stopped after ${u.attempt} tries` };
  const secs = Math.max(0, Math.ceil(((u.atMs ?? 0) - relauncher.now) / 1000));
  return { text: secs ? `Rejoining in ${secs}s` : "Rejoining...", title: `Try ${u.attempt} of ${relauncher.recovery.maxTries}` };
}
