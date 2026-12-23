import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type CookieState = "valid" | "invalid" | "banned" | "unchecked";

export type Overrides = {
  fpsCap: number | null;
  lowestGraphics: boolean | null;
  hide3d: boolean | null;
  priority: "normal" | "belowNormal" | "idle" | null;
  cpuLimit: number | null;
  startTiny: boolean | null;
  mute: boolean | null;
  rejoin: boolean | null;
};

export type Account = {
  id: number;
  userId: number;
  name: string;
  displayName: string;
  avatarUrl: string | null;
  cookie: CookieState;
  robux: number;
  premium: boolean;
  group: string;
  proxyId: number | null;
  fullQuality: boolean;
  isMain: boolean;
  alias: string;
  overrides: Overrides;
};

export type CheckSummary = { valid: number; invalid: number; failed: number };

export const accounts = $state<Account[]>([]);
export const status = $state({ checking: false });
export const prefs = $state({ keepMainOut: true });

export const labelOf = (a: Account) => a.alias || a.name;
export const labelOfUser = (userId: number) => {
  const a = accounts.find((x) => x.userId === userId);
  return a ? labelOf(a) : String(userId);
};
export const overrideCount = (a: Account) => Object.values(a.overrides).filter((v) => v !== null).length;
export const setAlias = (id: number, alias: string) => invoke("accounts_set_alias", { id, alias });
export const setOverrides = (ids: number[], overrides: Overrides) => invoke<number>("accounts_set_overrides", { ids, overrides });

export const launchable = (list: Account[]) => list.filter((a) => !(prefs.keepMainOut && a.isMain));

async function loadPrefs() {
  prefs.keepMainOut = (await invoke<{ keepMainOut: boolean }>("launch_settings_get")).keepMainOut;
}

export function stats(list: Account[]) {
  return {
    total: list.length,
    valid: list.filter((a) => a.cookie === "valid").length,
    invalid: list.filter((a) => a.cookie === "invalid").length,
    banned: list.filter((a) => a.cookie === "banned").length,
    premium: list.filter((a) => a.premium).length,
    robux: list.reduce((sum, a) => sum + a.robux, 0),
  };
}

async function load() {
  const list = await invoke<Account[]>("accounts_list");
  accounts.splice(0, accounts.length, ...list);
}

let pending: ReturnType<typeof setTimeout> | undefined;
function reloadSoon() {
  pending ??= setTimeout(() => {
    pending = undefined;
    load();
  }, 100);
}

export function watchAccounts() {
  load();
  loadPrefs();
  return listen<{ type: string; area?: string }>("core://event", (e) => {
    if (e.payload.type.startsWith("account")) reloadSoon();
    else if (e.payload.type === "settingsChanged" && e.payload.area === "launch") loadPrefs();
  });
}

export const addAccount = (cookie: string, group?: string) =>
  invoke<string>("accounts_add", { cookie, group });

export const signIn = (group?: string, username?: string, password?: string) =>
  invoke<string | null>("accounts_sign_in", { group, username, password });

export const importRam = (data: Uint8Array) =>
  invoke<{ added: number; failed: string[] }>("accounts_import_ram", { data: Array.from(data) });

export type BatchLine =
  | { n: number; kind: "cookie"; value: string }
  | { n: number; kind: "login"; username: string; password: string }
  | { n: number; kind: "bad" };

export function parseBatch(text: string): BatchLine[] {
  return text
    .split(/\r?\n/)
    .map((raw, i) => ({ raw: raw.trim(), n: i + 1 }))
    .filter(({ raw }) => raw && !raw.startsWith("#"))
    .map(({ raw, n }): BatchLine => {
      const at = raw.indexOf("_|WARNING:");
      if (at >= 0) return { n, kind: "cookie", value: raw.slice(at) };
      const colon = raw.indexOf(":");
      if (colon > 0 && colon < raw.length - 1)
        return { n, kind: "login", username: raw.slice(0, colon), password: raw.slice(colon + 1) };
      return { n, kind: "bad" };
    });
}

export const setGroup = (ids: number[], group: string) => invoke<number>("accounts_set_group", { ids, group });

export async function moveAccount(id: number, before: number | null) {
  const moved = accounts.find((a) => a.id === id);
  if (!moved || id === before) return;
  const rest = accounts.filter((a) => a.id !== id);
  const at = before === null ? rest.length : rest.findIndex((a) => a.id === before);
  rest.splice(at, 0, moved);
  accounts.splice(0, accounts.length, ...rest);
  try {
    await invoke("accounts_reorder", { ids: rest.map((a) => a.id) });
  } catch (err) {
    await load();
    throw err;
  }
}

export const setMain = (id: number | null) => invoke("accounts_set_main", { id });
export const browseAs = (id: number) => invoke("accounts_browse", { id });
export const copyCookie = (id: number) => invoke<number>("accounts_copy_cookie", { id });
export const setFullQuality = (ids: number[], on: boolean) => invoke<number>("accounts_set_full_quality", { ids, on });

export const removeAccounts = (ids: number[]) => invoke<number>("accounts_remove", { ids });

export async function checkAccounts(ids?: number[]) {
  status.checking = true;
  try {
    return await invoke<CheckSummary>("accounts_refresh", { ids });
  } finally {
    status.checking = false;
  }
}
