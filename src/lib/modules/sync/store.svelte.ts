import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type SyncSettings = { main: number | null; followers: number[]; hotkey: string; pauseMs: number };
type Status = { settings: SyncSettings; on: boolean; hotkeyTaken: boolean };
type Click = { type: "clickRepeated"; done: number; total: number; otherSize: number };

export const sync = $state({
  settings: { main: null, followers: [], hotkey: "F8", pauseMs: 50 } as SyncSettings,
  on: false,
  hotkeyTaken: false,
  last: null as Click | null,
  notice: "",
});

async function load() {
  Object.assign(sync, await invoke<Status>("sync_get"));
}

export function watchSync() {
  load();
  return listen<Click | { type: "settingsChanged"; area: string }>("core://event", ({ payload }) => {
    if (payload.type === "clickRepeated") sync.last = payload;
    else if (payload.type === "settingsChanged" && payload.area === "sync") load();
  });
}

export async function saveSync(change: Partial<SyncSettings>) {
  Object.assign(sync.settings, change);
  try {
    await invoke("sync_set", { settings: sync.settings });
    sync.notice = "";
  } catch (err) {
    sync.notice = String(err);
    await load();
  }
}

export async function switchSync(on: boolean) {
  sync.notice = "";
  if (on) sync.last = null;
  try {
    await invoke("sync_switch", { on });
  } catch (err) {
    sync.notice = String(err);
  }
}
