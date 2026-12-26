import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Game } from "../launcher/games.svelte";

export type Row = { state: "waiting" | "joining" | "playing" | "done" | "stopped" | "failed"; placeId: number | null; until: number | null; played: number; text: string | null };

const SAVED = "warmer.play";

export const plan = $state({
  games: [] as Pick<Game, "placeId" | "name" | "icon">[],
  minutes: 20,
  gamesEach: 2,
  atOnce: 3,
  random: false,
  ...JSON.parse(localStorage.getItem(SAVED) ?? "{}"),
});
export const play = $state({ running: false, rows: {} as Record<string, Row> });

export type Popular = Game & { genre: string };
export const mix = $state({ games: [] as Popular[], error: "" });

export async function loadMix() {
  if (mix.games.length) return;
  mix.error = "";
  try {
    mix.games = await invoke<Popular[]>("warmer_play_mix");
  } catch (err) {
    mix.error = String(err);
  }
}

async function load() {
  Object.assign(play, await invoke<{ running: boolean; rows: Record<string, Row> }>("warmer_play_status"));
}

export function watchPlay() {
  load();
  return listen<{ type: string; area?: string }>("core://event", (e) => {
    if (e.payload.type === "settingsChanged" && e.payload.area === "warmerPlay") load();
  });
}

export function startPlay(ids: number[]) {
  localStorage.setItem(SAVED, JSON.stringify(plan));
  const { games, minutes, gamesEach, atOnce, random } = plan;
  return invoke("warmer_play", { plan: { ids, placeIds: games.map((g: { placeId: number }) => g.placeId), minutes, gamesEach, atOnce, random } });
}

export const stopPlay = () => invoke("warmer_play_stop");
