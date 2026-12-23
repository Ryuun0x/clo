import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type SavedLink = { name: string; link: string; placeId: number | null };

export const links = $state({ list: [] as SavedLink[] });

async function load() {
  links.list = await invoke<SavedLink[]>("links_get");
}

export function watchLinks() {
  load();
  return listen<{ type: string; area?: string }>("core://event", (e) => {
    if (e.payload.type === "settingsChanged" && e.payload.area === "links") load();
  });
}

export const saveLink = (link: SavedLink) => invoke("links_save", { link });
export const removeLink = (link: string) => invoke("links_remove", { link });
