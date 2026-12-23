<script lang="ts">
  const WAIT = 450;
  const EDGE = 8;

  let tip: HTMLDivElement;
  let text = $state("");
  let on: HTMLElement | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function hide() {
    clearTimeout(timer);
    on = null;
    if (tip.matches(":popover-open")) tip.hidePopover();
  }

  function take(el: HTMLElement) {
    const title = el.getAttribute("title");
    if (title === null) return;
    el.dataset.tip = title;
    el.removeAttribute("title");
    if (title && title !== el.getAttribute("aria-label")) el.setAttribute("aria-description", title);
    else el.removeAttribute("aria-description");
  }

  function show(el: HTMLElement) {
    if (!el.isConnected || !el.dataset.tip) return;
    text = el.dataset.tip;
    tip.textContent = text;
    tip.showPopover();
    const at = el.getBoundingClientRect();
    const own = tip.getBoundingClientRect();
    const left = Math.min(Math.max(EDGE, at.left + at.width / 2 - tip.offsetWidth / 2), innerWidth - tip.offsetWidth - EDGE);
    const below = at.bottom + 6 + own.height + EDGE <= innerHeight;
    tip.style.left = `${left}px`;
    tip.style.top = `${below ? at.bottom + 6 : at.top - 6 - tip.offsetHeight}px`;
  }

  function over(e: Event) {
    const el = (e.target as Element).closest<HTMLElement>("[title], [data-tip]");
    if (el === on) return;
    hide();
    if (!el) return;
    take(el);
    if (e.type === "focusin" && !el.matches(":focus-visible")) return;
    on = el;
    timer = setTimeout(() => on === el && show(el), WAIT);
  }
</script>

<svelte:document onpointerover={over} onfocusin={over} onpointerdowncapture={hide} onkeydowncapture={hide} onscrollcapture={hide} onpointerleave={hide} />

<div class="tip" popover="manual" role="tooltip" bind:this={tip}></div>

<style>
  .tip {
    position: fixed;
    inset: auto;
    max-width: 260px;
    margin: 0;
    padding: 6px 10px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--raised);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.45);
    color: var(--text);
    font-size: 11.5px;
    line-height: 1.45;
    overflow-wrap: anywhere;
    pointer-events: none;
    opacity: 1;
    transition: opacity 125ms ease;
  }

  @starting-style {
    .tip:popover-open {
      opacity: 0;
    }
  }
</style>
