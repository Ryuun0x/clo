import { convertFileSrc, invoke } from "@tauri-apps/api/core";

type Saved = { path: string; whole: boolean };
export type Picture = { url: string; crop: string | null };

const saved = $state<Record<string, Picture | null>>({});
const asked = new Set<string>();
let queue: string[] = [];

function cropOf(icon: string) {
  const [, spot, sheet] = icon.split("/");
  const [x, y, w, h] = spot.split(",").map(Number);
  const [across, down] = sheet.split(",").map(Number);
  return `background-size: ${(across / w) * 100}% ${(down / h) * 100}%; background-position: ${(x / (across - w)) * 100}% ${(y / (down - h)) * 100}%`;
}

async function load() {
  const icons = queue;
  queue = [];
  let found: Record<string, Saved | null> = {};
  try {
    found = await invoke<typeof found>("dashboard_pictures", { icons });
  } catch {
    found = {};
  }
  for (const icon of icons) {
    if (!(icon in found)) asked.delete(icon);
    else {
      const file = found[icon];
      saved[icon] = file && { url: convertFileSrc(file.path), crop: file.whole ? null : cropOf(icon) };
    }
  }
}

export function want(icons: string[]) {
  for (const icon of icons) {
    if (asked.has(icon)) continue;
    asked.add(icon);
    if (!queue.length) setTimeout(load);
    queue.push(icon);
  }
}

export function pictureOf(icons: string[]): Picture | null {
  for (const icon of icons) if (saved[icon]) return saved[icon];
  return null;
}
