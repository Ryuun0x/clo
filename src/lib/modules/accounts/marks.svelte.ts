import { statusOf } from "../watcher/store.svelte";
import { elsewhere } from "./history.svelte";
import { colorSets, markColors } from "./marks";
import { accounts, type Account } from "./store.svelte";

const KEY = "clo.colorBy";

export type ColorBy = "group" | "server";
export const marks = $state({ by: (localStorage.getItem(KEY) === "server" ? "server" : "group") as ColorBy });

export function colorBy(by: ColorBy) {
  marks.by = by;
  localStorage.setItem(KEY, by);
}

function serverOf(a: Account) {
  const here = statusOf(a.userId);
  return (here?.state === "inGame" ? here.jobId : elsewhere(a.userId)?.jobId) ?? "";
}

const heldGroups = new Map<string, string>();
const heldServers = new Map<string, string>();
const colors = $derived(marks.by === "server" ? colorSets(accounts, serverOf, heldServers) : markColors(accounts, heldGroups));

export const markOf = (a: Account) => colors.get(a.id);
