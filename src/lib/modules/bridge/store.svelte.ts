import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Hub = {
  userId: number;
  placeId: number | null;
  hub: string | null;
  stalled: boolean;
  fps: number | null;
  low: number | null;
  sinceMs: number;
  beats: number;
};

export const bridge = $state({ hubs: [] as Hub[] });

export async function loadHubs() {
  bridge.hubs = await invoke<Hub[]>("bridge_status");
}

type Frames = { type: "clientFrames"; userId: number; fps: number; low: number };

export function watchBridge() {
  loadHubs();
  return listen<{ type: string }>("core://event", (e) => {
    const t = e.payload.type;
    if (t === "clientFrames") {
      const f = e.payload as Frames;
      for (const h of bridge.hubs.filter((h) => h.userId === f.userId)) {
        h.fps = f.fps;
        h.low = f.low;
      }
    } else if (t.startsWith("hub") || t === "clientStalled") loadHubs();
  });
}

export const hubOf = (userId: number) => bridge.hubs.find((h) => h.userId === userId);
