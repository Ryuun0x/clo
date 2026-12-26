import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { accounts, type Account } from "../accounts/store.svelte";

export type Look = { userId: number; name: string; avatarType: string; items: { id: number; name: string }[] };
export type Step = "items" | "body" | "wear" | "gifts" | "done";
export type Item = { id: number; name: string; state: "owned" | "missing" | "free" | "gift" };
export type Row = {
  id: number;
  userId: number;
  name: string;
  alias: string;
  avatarUrl: string | null;
  state: "waiting" | "now" | "done" | "failed" | "stopped";
  step: Step;
  items: Item[];
  before: string | null;
  after: string | null;
  worn: number;
  gotFree: number;
  gifts: number;
  error: string | null;
};
type Run = { started: number; source: { userId: number; name: string } | null; getFree: boolean; claimGifts: boolean; ids: number[]; done: number[] };
type Status = { running: boolean; run: Run | null; dressed: Record<string, number> };
type Warming = { type: "accountWarming"; id: number; step: "items" | "owned" | "missing" | "free" | "gift" | "body" | "wear" | "gifts" | "wait"; itemId: number | null; item: string | null; wait: number | null };
type Warmed = { type: "accountWarmed"; id: number; worn: number; gotFree: number; gifts: number; error: string | null };

const FIGURE_WAIT = 3000;
const FIGURE_TRIES = 6;

export const warm = $state({
  tab: "outfits" as "outfits" | "play",
  random: false,
  source: "",
  look: null as Look | null,
  figure: null as string | null,
  getFree: true,
  gifts: true,
  skip: true,
  last: null as Run | null,
  dressed: {} as Record<string, number>,
  waitUntil: null as number | null,
  picked: [] as number[],
  running: false,
  stopping: false,
  notice: "",
  rows: [] as Row[],
  shown: null as number | null,
  pictures: {} as Record<number, string | null>,
});

const figure = (userId: number) => invoke<string | null>("warmer_figure", { userId }).catch(() => null);

export async function preview(source: string) {
  warm.notice = "";
  warm.look = null;
  warm.figure = null;
  try {
    const look = await invoke<Look>("warmer_look", { source });
    warm.look = look;
    for (const item of look.items) picture(item.id);
    warm.figure = await figure(look.userId);
  } catch (err) {
    warm.notice = String(err);
  }
}

async function newFigure(row: Row) {
  for (let i = 0; i < FIGURE_TRIES; i += 1) {
    await new Promise((r) => setTimeout(r, FIGURE_WAIT));
    const found = await figure(row.userId);
    if (found && found !== row.before) {
      row.after = found;
      return;
    }
  }
}

let wanted: number[] = [];
let asking: ReturnType<typeof setTimeout> | undefined;

export function picture(id: number) {
  if (id in warm.pictures || wanted.includes(id)) return;
  wanted.push(id);
  clearTimeout(asking);
  asking = setTimeout(async () => {
    const ids = wanted;
    wanted = [];
    Object.assign(warm.pictures, await invoke<Record<number, string | null>>("warmer_pictures", { ids }).catch(() => ({})));
  }, 300);
}

function follow(e: Warming | Warmed) {
  const row = warm.rows.find((r) => r.id === e.id);
  if (!row) return;
  if (e.type === "accountWarmed") {
    Object.assign(row, { state: e.error ? "failed" : "done", worn: e.worn, gotFree: e.gotFree, gifts: e.gifts, error: e.error });
    if (!e.error) row.step = "done";
    if (e.worn) newFigure(row);
    return;
  }
  if (row.state === "waiting") {
    row.state = "now";
    figure(row.userId).then((f) => (row.before ??= f));
  }
  if (e.step === "wait") {
    warm.waitUntil = e.wait ? Date.now() + e.wait * 1000 : null;
    return;
  }
  if (e.itemId === null) {
    if (e.step === "body" || e.step === "wear" || e.step === "gifts") row.step = e.step;
    return;
  }
  const state = e.step as Item["state"];
  const item = row.items.find((i) => i.id === e.itemId);
  if (item) item.state = state;
  else row.items.push({ id: e.itemId, name: e.item ?? "", state });
  picture(e.itemId);
}

const row = (a: Account, done = false): Row => ({
  id: a.id,
  userId: a.userId,
  name: a.name,
  alias: a.alias,
  avatarUrl: a.avatarUrl,
  state: done ? "done" : "waiting",
  step: done ? "done" : "items",
  items: [],
  before: null,
  after: null,
  worn: 0,
  gotFree: 0,
  gifts: 0,
  error: null,
});
const rowsOf = (run: Run) => accounts.filter((a) => run.ids.includes(a.id)).map((a) => row(a, run.done.includes(a.id)));
export const leftOf = (run: Run) => accounts.filter((a) => a.cookie === "valid" && run.ids.includes(a.id) && !run.done.includes(a.id));

let joined = false;

function begin(rows: Row[]) {
  Object.assign(warm, { running: true, stopping: false, notice: "", rows, shown: null, waitUntil: null });
}

function finish(problem = "") {
  for (const r of warm.rows) if (r.state === "waiting" || r.state === "now") r.state = "stopped";
  const done = warm.rows.filter((r) => r.state === "done").length;
  warm.notice = problem || `${warm.stopping ? "Stopped. " : ""}Dressed ${done} of ${warm.rows.length} account${warm.rows.length === 1 ? "" : "s"}`;
  warm.waitUntil = null;
  warm.running = joined = false;
}

async function refresh() {
  const now = await invoke<Status>("warmer_status");
  warm.last = now.run;
  warm.dressed = now.dressed;
  if (now.running && now.run && !warm.running) {
    begin(rowsOf(now.run));
    joined = true;
  } else if (!now.running && joined) finish();
}

let watching: Promise<unknown> | undefined;

export async function watch() {
  watching ??= listen<Warming | Warmed | { type: "settingsChanged"; area: string }>("core://event", ({ payload }) => {
    if (payload.type === "accountWarming" || payload.type === "accountWarmed") follow(payload);
    else if (payload.type === "settingsChanged" && payload.area === "warmer") refresh();
  });
  await watching;
  await refresh();
}

async function work(rows: Row[], command: string, args?: Record<string, unknown>) {
  if (warm.running || !rows.length) return;
  begin(rows);
  try {
    await invoke(command, args);
    await new Promise((r) => setTimeout(r, 200));
    finish();
  } catch (err) {
    finish(String(err));
  }
}

export function dress(list: Account[]) {
  const source = warm.random || !warm.look ? null : { userId: warm.look.userId, name: warm.look.name };
  if (!warm.random && !source) return;
  return work(list.map((a) => row(a)), "warmer_apply", { source, ids: list.map((a) => a.id), getFree: warm.getFree, claimGifts: warm.gifts });
}

export function carryOn() {
  if (warm.last) return work(rowsOf(warm.last), "warmer_continue");
}

export const forget = () => invoke("warmer_forget").catch((err) => (warm.notice = String(err)));

export function stopDressing() {
  warm.stopping = true;
  return invoke("warmer_stop");
}
