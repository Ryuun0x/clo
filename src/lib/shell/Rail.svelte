<script lang="ts">
  import { page } from "$app/state";
  import { nav } from "./nav";

  let rail: HTMLElement;
  let mark = $state({ y: 0, on: false });
  let tip = $state({ y: 0, text: "", on: false });

  function hint(e: Event & { currentTarget: HTMLElement }, text: string) {
    const box = e.currentTarget.getBoundingClientRect();
    tip = { y: box.top + box.height / 2, text, on: true };
  }

  const active = (href: string) =>
    href === "/" ? page.url.pathname === "/" : page.url.pathname.startsWith(href);

  function place() {
    const el = rail?.querySelector<HTMLElement>("a.active");
    mark = el ? { y: el.offsetTop, on: true } : { ...mark, on: false };
  }

  $effect(() => {
    void page.url.pathname;
    place();
    const size = new ResizeObserver(place);
    size.observe(rail);
    return () => size.disconnect();
  });
</script>

<nav bind:this={rail} onpointerleave={() => (tip.on = false)}>
  <span class="mark" style="transform: translateY({mark.y}px); opacity: {mark.on ? 1 : 0}"></span>
  {#each nav as item (item.href)}
    <a href={item.href} aria-label={item.label} aria-current={active(item.href) ? "page" : undefined} class={{ active: active(item.href) }} onpointerenter={(e) => hint(e, item.label)} onfocus={(e) => e.currentTarget.matches(":focus-visible") && hint(e, item.label)} onblur={() => (tip.on = false)}>
      <item.icon size={17} />
    </a>
  {/each}
</nav>
<span class={["tip", { on: tip.on }]} style="top: {tip.y}px" aria-hidden="true">{tip.text}</span>

<style>
  nav {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: clamp(6px, 1.6vh, 14px);
    width: 58px;
    padding: 10px 0;
    overflow-y: auto;
    scrollbar-width: none;
    border-radius: var(--radius);
    background: var(--card);
    border: 1px solid var(--line);
  }

  .mark {
    position: absolute;
    top: 0;
    left: 8px;
    width: 40px;
    height: 40px;
    border-radius: 12px;
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1px var(--accent-line);
    pointer-events: none;
    transition:
      transform 320ms var(--ease-out),
      opacity 150ms ease;
  }

  .mark::before {
    content: "";
    position: absolute;
    top: 11px;
    left: -9px;
    width: 3px;
    height: 18px;
    border-radius: 0 3px 3px 0;
    background: var(--accent);
  }

  a {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 12px;
    color: var(--muted);
  }

  a:last-child {
    margin-top: auto;
  }

  a.active {
    color: var(--accent);
  }

  a :global(svg) {
    transition: transform 200ms var(--ease-out);
  }

  .tip {
    position: fixed;
    left: 78px;
    z-index: 20;
    padding: 6px 10px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--popover);
    box-shadow: 0 10px 24px rgba(0, 0, 0, 0.45);
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    transform: translate(-4px, -50%);
    transition:
      opacity 125ms var(--ease-out),
      transform 160ms var(--ease-out);
  }

  .tip.on {
    opacity: 1;
    transform: translate(0, -50%);
  }

  @media (hover: hover) and (pointer: fine) {
    a:hover:not(.active) {
      color: var(--text);
      background: rgba(255, 255, 255, 0.04);
    }

    a:hover :global(svg) {
      transform: scale(1.12);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .mark,
    .tip {
      transition: opacity 150ms ease;
    }

    a:hover :global(svg) {
      transform: none;
    }
  }
</style>
