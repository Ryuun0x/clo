import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { aliasGroups } from "./marks";
import { accounts, befriend, friendsOf, labelOf, type Account } from "./store.svelte";

const GAP = 3000;
const WAIT = 60_000;
const WAIT_MOST = 300_000;
const WAITS = 5;
const MISSES = 3;
const CHECKS = 3;

export type Link = "friends" | "sending" | "accepting" | "failed";
export type Pair = readonly [Account, Account];

export const friends = $state({
  picked: [] as number[],
  all: true,
  hub: 0,
  links: {} as Record<string, Link>,
  running: null as "check" | "add" | null,
  stopping: false,
  notice: "",
  blocked: [] as number[],
  out: [] as { id: number; name: string; text: string }[],
  log: [] as { a: Account; b: Account | null; text: string; bad: boolean }[],
  now: null as Pair | null,
  waitUntil: null as number | null,
});

export const keyOf = (a: number, b: number) => (a < b ? `${a}-${b}` : `${b}-${a}`);
export const members = () => aliasGroups(accounts.filter((a) => a.cookie === "valid" && friends.picked.includes(a.id)));

export function pairsOf(list: Account[], all: boolean, hub: number): Pair[] {
  if (all) return list.flatMap((a, i) => list.slice(i + 1).map((b) => [a, b] as const));
  const center = list.find((a) => a.id === hub);
  return center ? list.filter((b) => b.id !== hub).map((b) => [center, b] as const) : [];
}

export function stop() {
  friends.stopping = true;
}

function setAside(a: Account, text: string) {
  if (!friends.out.some((o) => o.id === a.id)) friends.out.push({ id: a.id, name: labelOf(a), text });
}

const skipped = (a: Account) => friends.blocked.includes(a.id) || friends.out.some((o) => o.id === a.id);
const stillIn = async (id: number) => (await invoke<Account[]>("accounts_list")).find((a) => a.id === id)?.cookie === "valid";

async function pause(ms: number) {
  for (const end = Date.now() + ms; Date.now() < end && !friends.stopping; ) await new Promise((r) => setTimeout(r, Math.min(500, ms)));
}

async function patient<T>(ask: () => Promise<T>, limited: (answer: T) => boolean): Promise<T | null> {
  for (let tries = 0; !friends.stopping; tries += 1) {
    try {
      const answer = await ask();
      if (!limited(answer) || tries >= WAITS) return answer;
    } catch (err) {
      if (!String(err).includes("rate limiting") || tries >= WAITS) throw err;
    }
    const ms = Math.min(WAIT * 2 ** tries, WAIT_MOST);
    friends.waitUntil = Date.now() + ms;
    await pause(ms);
    friends.waitUntil = null;
  }
  return null;
}

async function look(pairs: Pair[]) {
  let missed = 0;
  for (const a of new Set(pairs.map(([a]) => a))) {
    const others = pairs.filter(([x]) => x === a).map(([, b]) => b);
    friends.notice = `Checking the friends of ${labelOf(a)}`;
    try {
      const answer = await patient(() => friendsOf(a.id, others.map((b) => b.userId)), () => false);
      if (!answer) return;
      const found = new Set(answer);
      for (const b of others) {
        if (found.has(b.userId)) friends.links[keyOf(a.id, b.id)] = "friends";
        else delete friends.links[keyOf(a.id, b.id)];
      }
      missed = 0;
    } catch (err) {
      friends.log.unshift({ a, b: null, text: String(err), bad: true });
      if (!(await stillIn(a.id))) setAside(a, String(err));
      else if ((missed += 1) >= MISSES) throw err;
    }
  }
}

async function add(pairs: Pair[]) {
  const left = pairs.filter(([a, b]) => friends.links[keyOf(a.id, b.id)] !== "friends");
  let done = 0;
  let inARow = 0;
  const misses: Record<number, number> = {};
  let why = "";
  for (const [i, [a, b]] of left.entries()) {
    if (friends.stopping) break;
    if (skipped(a) || skipped(b)) continue;
    if (i) await pause(GAP);
    if (friends.stopping) break;
    const key = keyOf(a.id, b.id);
    const ask = () => {
      friends.links[key] = "sending";
      friends.now = [a, b];
      friends.notice = `${labelOf(a)} is adding ${labelOf(b)}`;
      return befriend(a.id, b.id);
    };
    const r = await patient(ask, (x) => x.outcome === "stop").catch((err) => ({ outcome: "failed", text: String(err), who: a.id }));
    if (!r) {
      delete friends.links[key];
      break;
    }
    const good = r.outcome === "friends";
    friends.links[key] = good ? "friends" : "failed";
    friends.log.unshift({ a, b, text: good ? "" : r.text, bad: !good });
    const at = r.who === b.id ? b : a;
    if (good) {
      done += 1;
      inARow = misses[a.id] = misses[b.id] = 0;
    } else if (r.outcome === "needsCheck") friends.blocked.push(at.id);
    else if (r.outcome === "out") setAside(at, r.text);
    else if ((misses[at.id] = (misses[at.id] ?? 0) + 1) >= MISSES) {
      setAside(at, r.text);
      inARow += 1;
    }
    if (r.outcome === "stop" || inARow >= MISSES || friends.blocked.length >= CHECKS) {
      why = r.text;
      break;
    }
  }
  const checks = friends.blocked.length ? ` ${friends.blocked.length} account${friends.blocked.length === 1 ? " needs" : "s need"} a check from you.` : "";
  const aside = friends.out.length ? ` ${friends.out.length} account${friends.out.length === 1 ? " was" : "s were"} set aside.` : "";
  if (!left.length) friends.notice = "They are all friends already";
  else if (why) friends.notice = `Stopped after ${done} of ${left.length}. ${why}.${checks}${aside}`;
  else friends.notice = `${friends.stopping ? "Stopped. " : ""}Added ${done} of ${left.length} pairs.${checks}${aside}`;
}

export async function run(job: "check" | "add", pairs: Pair[]) {
  if (friends.running || !pairs.length) return;
  Object.assign(friends, { running: job, stopping: false, blocked: [], out: [], log: [], now: null, waitUntil: null });
  const unlisten = await listen<{ type: string; from: number; to: number }>("core://event", ({ payload: e }) => {
    if (e.type === "friendRequested") friends.links[keyOf(e.from, e.to)] = "accepting";
  });
  try {
    await look(pairs);
    if (friends.stopping) friends.notice = "Stopped";
    else if (job === "add") await add(pairs);
    else friends.notice = "";
  } catch (err) {
    friends.notice = String(err);
  } finally {
    unlisten();
    friends.running = friends.now = friends.waitUntil = null;
  }
}
