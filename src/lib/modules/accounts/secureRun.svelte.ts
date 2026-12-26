import { accounts, addEmail, emailOf, turnOnTwoStep, type Account, type Outcome } from "./store.svelte";

const KEY = "clo.email";
const GAP = 3000;

export type Job = "check" | "email" | "twoStep";
export type Line = { outcome: Outcome | null; text: string };

export const secure = $state({
  picked: [] as number[],
  email: localStorage.getItem(KEY) ?? "",
  shared: "",
  passwords: {} as Record<number, string>,
  lines: {} as Record<number, Line>,
  running: null as Job | null,
  current: null as number | null,
  done: 0,
  total: 0,
  notice: "",
});

let onPage = false;

export const chosen = () => accounts.filter((a) => secure.picked.includes(a.id));
export const needsEmail = (a: Account) => a.email !== "verified" && secure.lines[a.id]?.outcome !== "sent";
export const needsTwoStep = (a: Account) => a.email === "verified" && !a.twoStep;

export function enter() {
  onPage = true;
  return () => {
    onPage = false;
    forget();
  };
}

function forget() {
  if (onPage || secure.running) return;
  secure.shared = "";
  secure.passwords = {};
}

export function stop() {
  secure.running = null;
}

const verb = { check: "Checked", email: "Added your email to", twoStep: "Turned on 2-step for" };

export async function run(job: Job, list: Account[]) {
  if (secure.running || !list.length) return;
  Object.assign(secure, { running: job, done: 0, total: list.length, notice: "" });
  if (job === "email") localStorage.setItem(KEY, secure.email.trim());
  let good = 0;
  for (const [i, a] of list.entries()) {
    if (i && job !== "check") await new Promise((r) => setTimeout(r, GAP));
    if (!secure.running) break;
    secure.current = a.id;
    let line: Line = { outcome: null, text: "" };
    try {
      if (job === "check") await emailOf(a.id);
      else {
        const password = secure.passwords[a.id] || secure.shared;
        line = await (job === "email" ? addEmail(a.id, secure.email, password) : turnOnTwoStep(a.id, password));
      }
    } catch (err) {
      line = { outcome: "failed", text: String(err) };
    }
    secure.lines[a.id] = line;
    secure.done += 1;
    if (line.outcome === null || ["sent", "verified", "on"].includes(line.outcome)) good += 1;
    if (line.outcome === "stop") {
      secure.notice = `Stopped: ${line.text}.`;
      break;
    }
  }
  secure.notice ||= `${verb[job]} ${good} of ${list.length}`;
  secure.current = null;
  secure.running = null;
  forget();
}
