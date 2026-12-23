import type { Account } from "../accounts/store.svelte";
import { hubOf } from "../bridge/store.svelte";
import { farms } from "../farms/store.svelte";
import { launcher } from "../launcher/store.svelte";
import { rejoinLabel } from "../relauncher/store.svelte";
import { statusOf } from "./store.svelte";

export type Tone = "ok" | "wait" | "bad" | "off";

export function stateOf(a: Account, farming = false): { text: string; tone: Tone } {
  const rejoin = rejoinLabel(a.userId);
  if (rejoin && rejoin.text !== "Gave up") return { text: rejoin.text, tone: "wait" };
  const status = statusOf(a.userId);
  if (hubOf(a.userId)?.stalled) return { text: "Frozen", tone: "bad" };
  if (status?.state === "inGame") return { text: "In game", tone: "ok" };
  if (status?.state === "disconnected") return { text: `Disconnected: ${status.reason}`, tone: "bad" };
  if (launcher.running.includes(a.id)) return { text: "Loading", tone: "wait" };
  if (launcher.waiting.includes(a.id)) return { text: "Next in line", tone: "wait" };
  if (a.cookie === "invalid" || a.cookie === "banned") return { text: "Needs to sign in again", tone: "bad" };
  if (!farming) return rejoin ? { text: rejoin.text, tone: "bad" } : { text: "Closed", tone: "off" };
  if (farms.paused.includes(a.id)) return { text: "Paused until you press Resume", tone: "off" };
  const until = farms.hold[a.id];
  if (until > Date.now()) return { text: `Tries again at ${new Date(until).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`, tone: "bad" };
  return { text: "Starting soon", tone: "wait" };
}
