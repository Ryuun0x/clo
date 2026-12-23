import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type ClientStatus =
  | { state: "inGame"; placeId: number | null; jobId: string | null }
  | { state: "disconnected"; reason: string };

export const watcher = $state({ statuses: {} as Record<string, ClientStatus> });

async function load() {
  watcher.statuses = await invoke<Record<string, ClientStatus>>("watcher_status");
}

export function watchClients() {
  load();
  return listen<{ type: string }>("core://event", (e) => {
    if (e.payload.type.startsWith("client")) load();
  });
}

export const statusOf = (userId: number): ClientStatus | undefined => watcher.statuses[userId];
