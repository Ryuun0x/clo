import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Proxy = {
  id: number;
  label: string;
  state: "unchecked" | "ok" | "failed";
  latencyMs: number | null;
  error: string | null;
};

export const proxies = $state<Proxy[]>([]);
export const proxyStatus = $state({ testing: false });

async function load() {
  const list = await invoke<Proxy[]>("proxies_list");
  proxies.splice(0, proxies.length, ...list);
}

let pending: ReturnType<typeof setTimeout> | undefined;
export function watchProxies() {
  load();
  return listen<{ type: string }>("core://event", (e) => {
    if (!e.payload.type.startsWith("prox")) return;
    pending ??= setTimeout(() => {
      pending = undefined;
      load();
    }, 100);
  });
}

export const addProxies = (text: string) =>
  invoke<{ added: number; duplicates: number; invalid: string[] }>("proxies_add", { text });

export const removeProxies = (ids: number[]) => invoke<number>("proxies_remove", { ids });

export async function testProxies(ids?: number[]) {
  proxyStatus.testing = true;
  try {
    return await invoke<{ ok: number; failed: number }>("proxies_test", { ids });
  } finally {
    proxyStatus.testing = false;
  }
}

export const setAccountProxy = (ids: number[], proxyId: number | null) =>
  invoke<number>("accounts_set_proxy", { ids, proxyId });

export const proxyLabel = (id: number | null) => (id == null ? null : (proxies.find((p) => p.id === id)?.label ?? null));
