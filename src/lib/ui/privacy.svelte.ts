const KEY = "clover.hideNames";

export const privacy = $state({ on: localStorage.getItem(KEY) === "1" });

export function applyPrivacy() {
  document.documentElement.classList.toggle("private", privacy.on);
}

export function togglePrivacy() {
  privacy.on = !privacy.on;
  localStorage.setItem(KEY, privacy.on ? "1" : "0");
  applyPrivacy();
}
