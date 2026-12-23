export function segPill(seg: HTMLElement) {
  const pill = document.createElement("span");
  pill.className = "seg-pill";
  seg.prepend(pill);
  seg.dataset.pill = "";

  const place = () => {
    const active = seg.querySelector<HTMLElement>("button.active");
    pill.style.opacity = active ? "1" : "0";
    if (!active) return;
    const top = active.offsetTop;
    const left = active.offsetLeft;
    const right = seg.clientWidth - left - active.offsetWidth;
    const bottom = seg.clientHeight - top - active.offsetHeight;
    pill.style.clipPath = `inset(${top}px ${right}px ${bottom}px ${left}px round 8px)`;
  };

  place();
  const classes = new MutationObserver(place);
  classes.observe(seg, { subtree: true, childList: true, attributes: true, attributeFilter: ["class"] });
  const size = new ResizeObserver(place);
  size.observe(seg);

  return () => {
    classes.disconnect();
    size.disconnect();
    pill.remove();
    delete seg.dataset.pill;
  };
}
