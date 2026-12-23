import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Game = { placeId: number; universeId: number; name: string; icon: string | null; players?: number; favorites?: number; likes?: number };

export const games = $state({ favorites: [] as Game[], recent: [] as Game[] });

async function load() {
  Object.assign(games, await invoke<{ favorites: Game[]; recent: Game[] }>("games_saved"));
}

export function watchGames() {
  load();
  return listen<{ type: string; area?: string }>("core://event", (e) => {
    if (e.payload.type === "settingsChanged" && e.payload.area === "games") load();
  });
}

export const searchGames = (query: string) => invoke<Game[]>("games_search", { query });
export const isFavorite = (placeId: number) => games.favorites.some((g) => g.placeId === placeId);
export const setFavorite = (game: Game, on: boolean) => invoke("games_favorite", { game, on });
