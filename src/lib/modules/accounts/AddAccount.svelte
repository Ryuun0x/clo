<script lang="ts">
  import { Check, CircleAlert, Eye, EyeOff, FileJson, KeyRound, ListPlus, LockKeyhole, LogIn, UserPlus, X } from "@lucide/svelte";
  import { addAccount, importRam, parseBatch, signIn } from "./store.svelte";
  import { fade, fly, scale } from "svelte/transition";
  import { quintOut } from "svelte/easing";

  const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;

  let { onclose }: { onclose: () => void } = $props();

  type Method = "browser" | "cookie" | "many";
  const methods = [
    { value: "browser", title: "Sign in with Roblox", caption: "Use Roblox's own sign-in page", icon: LogIn },
    { value: "cookie", title: "Paste a cookie", caption: "One .ROBLOSECURITY cookie", icon: KeyRound },
    { value: "many", title: "Bulk add", caption: "A list, or a RAM file", icon: ListPlus },
  ] as const;

  let method = $state<Method>("browser");
  let cookie = $state("");
  let reveal = $state(false);
  let group = $state("");
  let list = $state("");
  let busy = $state(false);
  let progress = $state("");
  let error = $state("");
  let results = $state<{ ok: boolean; text: string }[]>([]);
  let dragging = $state(false);
  let stop = false;
  let picker = $state<HTMLInputElement>();

  const index = $derived(methods.findIndex((m) => m.value === method));
  const lines = $derived(parseBatch(list));
  const counts = $derived({
    cookies: lines.filter((l) => l.kind === "cookie").length,
    logins: lines.filter((l) => l.kind === "login").length,
    bad: lines.filter((l) => l.kind === "bad").length,
  });
  const close = () => !busy && onclose();
  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

  function choose(next: Method) {
    if (busy || next === method) return;
    method = next;
    error = "";
    results = [];
  }

  async function run(work: () => Promise<void>) {
    busy = true;
    error = "";
    try {
      await work();
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
      progress = "";
    }
  }

  const browser = () =>
    run(async () => {
      progress = "Waiting for you in the Roblox window";
      if (await signIn(group || undefined)) onclose();
    });

  const paste = () =>
    run(async () => {
      progress = "Checking with Roblox";
      await addAccount(cookie, group || undefined);
      cookie = "";
      onclose();
    });

  const many = () =>
    run(async () => {
      results = [];
      stop = false;
      const todo = [...lines.filter((l) => l.kind === "cookie"), ...lines.filter((l) => l.kind === "login")];
      for (const l of lines.filter((l) => l.kind === "bad"))
        results.push({ ok: false, text: `Line ${l.n}: use a cookie, user:pass:cookie or username:password` });
      for (const [i, l] of todo.entries()) {
        if (stop) break;
        try {
          if (l.kind === "cookie") {
            progress = `Checking cookie ${i + 1} of ${todo.length}`;
            results.push({ ok: true, text: `Added ${await addAccount(l.value)}` });
          } else if (l.kind === "login") {
            progress = `Sign in as ${l.username} in the Roblox window · ${i + 1} of ${todo.length}`;
            const name = await signIn(undefined, l.username, l.password);
            results.push(name ? { ok: true, text: `Added ${name}` } : { ok: false, text: `${l.username}: skipped` });
          }
        } catch (err) {
          results.push({ ok: false, text: `Line ${l.n}: ${err}` });
        }
      }
      list = "";
    });

  async function importFile(file: File | undefined) {
    if (!file || busy) return;
    await run(async () => {
      results = [];
      progress = "Checking each account with Roblox";
      const r = await importRam(new Uint8Array(await file.arrayBuffer()));
      results = [
        { ok: r.added > 0, text: `Imported ${plural(r.added, "account")}` },
        ...r.failed.map((text) => ({ ok: false, text })),
      ];
    });
  }

  function drop(e: DragEvent) {
    e.preventDefault();
    dragging = false;
    importFile(e.dataTransfer?.files[0]);
  }
</script>

<div class="backdrop" role="presentation" transition:fade={{ duration: 200 }} onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" role="dialog" aria-label="Add an account" transition:scale={{ start: reduce ? 1 : 0.96, duration: 220, easing: quintOut }}>
    <aside>
      <div class="brand">
        <div class="icon-tile"><UserPlus size={18} /></div>
        <div>
          <h2>New account</h2>
          <span><LockKeyhole size={11} /> Encrypted on this PC</span>
        </div>
      </div>

      <nav style="--idx: {index}">
        <span class="marker" aria-hidden="true"></span>
        {#each methods as m (m.value)}
          <button type="button" class={{ on: method === m.value }} disabled={busy && method !== m.value} onclick={() => choose(m.value)}>
            <span class="glyph"><m.icon size={16} /></span>
            <span class="words">
              <strong>{m.title}</strong>
              <small>{m.caption}</small>
            </span>
          </button>
        {/each}
      </nav>

      <p class="foot">Cookies are checked with Roblox before they're saved. Nothing is sent anywhere else.</p>
    </aside>

    <section>
      <button type="button" class="x btn-ghost" aria-label="Close" disabled={busy} onclick={close}><X size={16} /></button>

      {#key method}
        <div class="pane" in:fly={{ y: reduce ? 0 : 6, duration: 220, easing: quintOut }}>
          {#if method === "browser"}
            <h3>Sign in with Roblox</h3>
            <p class="lead">A private window opens on roblox.com. Clo keeps the session it creates, never your password.</p>
            <ol class="steps">
              <li class={{ done: busy }}>
                <i>{#if busy}<Check size={12} />{:else}1{/if}</i>
                <div><strong>Open the sign-in window</strong><span>Nothing from your browser is shared with it</span></div>
              </li>
              <li class={{ live: busy }}>
                <i>2</i>
                <div><strong>Sign in and pass any check</strong><span>Two-step codes and puzzles are yours to answer</span></div>
              </li>
              <li>
                <i>3</i>
                <div><strong>It closes by itself</strong><span>The account shows up in your list</span></div>
              </li>
            </ol>
            <label>
              <span class="label">Group</span>
              <input class="field" placeholder="Default" bind:value={group} disabled={busy} />
            </label>
          {:else if method === "cookie"}
            <h3>Paste a cookie</h3>
            <p class="lead">Copy the .ROBLOSECURITY value from a browser where that account is signed in.</p>
            <label>
              <span class="label">Cookie</span>
              <span class="secret">
                <input class="field" type={reveal ? "text" : "password"} autocomplete="off" spellcheck="false" placeholder="_|WARNING:-DO-NOT-SHARE-THIS..." bind:value={cookie} disabled={busy} />
                <button type="button" class="btn-ghost" aria-label={reveal ? "Hide cookie" : "Show cookie"} onclick={() => (reveal = !reveal)}>
                  {#if reveal}<EyeOff size={15} />{:else}<Eye size={15} />{/if}
                </button>
              </span>
            </label>
            <label>
              <span class="label">Group</span>
              <input class="field" placeholder="Default" bind:value={group} disabled={busy} />
            </label>
          {:else}
            <h3>Bulk add</h3>
            <p class="lead">One per line: a cookie, <code>user:pass:cookie</code>, or <code>username:password</code>. Sign-ins open one at a time with the form filled in; the password is never saved.</p>
            <textarea class="field" spellcheck="false" autocomplete="off" placeholder={"_|WARNING:-DO-NOT-SHARE-THIS...\nalt_one:password"} bind:value={list} disabled={busy}></textarea>
            {#if lines.length}
              <div class="chips" transition:fade={{ duration: 150 }}>
                {#if counts.cookies}<span>{plural(counts.cookies, "cookie")}</span>{/if}
                {#if counts.logins}<span>{plural(counts.logins, "sign-in")}</span>{/if}
                {#if counts.bad}<span class="bad">{counts.bad} unreadable</span>{/if}
              </div>
            {/if}
            <input
              type="file"
              accept=".json,.txt"
              hidden
              bind:this={picker}
              onchange={(e) => {
                importFile(e.currentTarget.files?.[0]);
                e.currentTarget.value = "";
              }}
            />
            <button
              type="button"
              class={{ drop: true, over: dragging }}
              disabled={busy}
              onclick={() => picker?.click()}
              ondragover={(e) => {
                e.preventDefault();
                dragging = true;
              }}
              ondragleave={() => (dragging = false)}
              ondrop={drop}
            >
              <FileJson size={18} />
              <span><strong>Import from RoALT or Roblox Account Manager</strong><small>Drop RoALT's cookie export or an AccountData.json here, or click to browse. A file locked with a RAM password can't be read.</small></span>
            </button>
          {/if}
        </div>
      {/key}

      {#if progress}<p class="progress" transition:fade={{ duration: 150 }}><span class="dot"></span>{progress}</p>{/if}
      {#if error}<p class="error" transition:fade={{ duration: 150 }}>{error}</p>{/if}
      {#if results.length}
        <ul class="results stagger">
          {#each results as r, i (i)}
            <li style="--i: {i}" class={{ bad: !r.ok }}>
              {#if r.ok}<Check size={13} />{:else}<CircleAlert size={13} />{/if}{r.text}
            </li>
          {/each}
        </ul>
      {/if}

      <div class="actions">
        {#if busy && method === "many"}
          <button type="button" class="btn-ghost" onclick={() => (stop = true)}>Stop after this one</button>
        {:else}
          <button type="button" class="btn-ghost" disabled={busy} onclick={close}>{results.length ? "Done" : "Cancel"}</button>
        {/if}
        {#if method === "browser"}
          <button type="button" class="btn-light" disabled={busy} onclick={browser}>{busy ? "Waiting..." : "Open sign-in window"}</button>
        {:else if method === "cookie"}
          <button type="button" class="btn-light" disabled={busy || !cookie.trim()} onclick={paste}>{busy ? "Checking..." : "Add account"}</button>
        {:else}
          <button type="button" class="btn-light" disabled={busy || lines.length === counts.bad} onclick={many}>
            {busy ? "Adding..." : lines.length > counts.bad ? `Add ${plural(lines.length - counts.bad, "account")}` : "Add accounts"}
          </button>
        {/if}
      </div>
    </section>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 20;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.6);
  }

  .dialog {
    width: min(780px, calc(100vw - 48px));
    min-height: 460px;
    max-height: calc(100vh - 48px);
    display: grid;
    grid-template-columns: 236px 1fr;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: #111217;
    box-shadow: 0 30px 80px rgba(0, 0, 0, 0.55);
  }

  aside {
    display: flex;
    flex-direction: column;
    gap: 22px;
    padding: 22px 14px 18px;
    background: #0d0e12;
    border-right: 1px solid var(--line);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 6px;
  }

  .brand .icon-tile {
    width: 40px;
    height: 40px;
  }

  h2 {
    margin: 0 0 3px;
    font-size: 15px;
    font-weight: 700;
  }

  .brand span {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    color: var(--faint);
  }

  nav {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .marker {
    position: absolute;
    inset: 0 0 auto;
    height: 58px;
    border-radius: var(--radius-sm);
    background: var(--card-inner);
    border: 1px solid var(--line);
    transform: translateY(calc(var(--idx) * 62px));
    transition: transform 260ms var(--ease-in-out);
  }

  nav button {
    position: relative;
    height: 58px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--muted);
    text-align: left;
    cursor: pointer;
  }

  nav button.on {
    color: var(--text);
  }

  @media (hover: hover) and (pointer: fine) {
    nav button:not(.on):not(:disabled):hover {
      color: var(--text);
    }
  }

  nav button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .glyph {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    flex: none;
    border-radius: 9px;
    background: rgba(255, 255, 255, 0.04);
    transition:
      background-color 200ms ease,
      color 200ms ease;
  }

  nav button.on .glyph {
    background: var(--light);
    color: var(--on-light);
  }

  .words {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .words strong {
    font-size: 13px;
    font-weight: 600;
  }

  .words small {
    font-size: 11px;
    color: var(--faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .foot {
    margin: auto 6px 0;
    font-size: 11px;
    line-height: 1.5;
    color: var(--faint);
  }

  section {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 26px 26px 22px;
    overflow-y: auto;
  }

  .x {
    position: absolute;
    top: 14px;
    right: 14px;
  }

  .pane {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  h3 {
    margin: 0;
    font-size: 19px;
    font-weight: 700;
  }

  .lead {
    margin: -6px 0 0;
    max-width: 46ch;
    font-size: 13px;
    line-height: 1.55;
    color: var(--muted);
  }

  code {
    font-family: ui-monospace, Consolas, monospace;
    font-size: 12px;
    color: var(--text);
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .steps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }

  .steps li {
    position: relative;
    display: flex;
    gap: 12px;
    padding-bottom: 14px;
  }

  .steps li:not(:last-child)::after {
    content: "";
    position: absolute;
    left: 11px;
    top: 26px;
    bottom: 4px;
    width: 1px;
    background: var(--line);
  }

  .steps i {
    display: grid;
    place-items: center;
    width: 23px;
    height: 23px;
    flex: none;
    border-radius: 50%;
    border: 1px solid var(--line);
    font-style: normal;
    font-size: 11px;
    color: var(--muted);
    transition:
      background-color 250ms ease,
      color 250ms ease,
      border-color 250ms ease;
  }

  .steps li.done i,
  .steps li.live i {
    background: var(--light);
    border-color: var(--light);
    color: var(--on-light);
  }

  .steps li.live i {
    animation: ring 1.6s var(--ease-out) infinite;
  }

  @keyframes ring {
    from {
      box-shadow: 0 0 0 0 rgba(244, 244, 246, 0.35);
    }
    to {
      box-shadow: 0 0 0 8px rgba(244, 244, 246, 0);
    }
  }

  .steps div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-top: 2px;
  }

  .steps strong {
    font-size: 13px;
    font-weight: 600;
  }

  .steps span {
    font-size: 12px;
    color: var(--faint);
  }

  .secret {
    position: relative;
    display: block;
  }

  .secret .field {
    width: 100%;
    padding-right: 44px;
    font-family: ui-monospace, Consolas, monospace;
    font-size: 12px;
  }

  .secret button {
    position: absolute;
    top: 50%;
    right: 4px;
    translate: 0 -50%;
  }

  textarea.field {
    height: 120px;
    padding: 12px 14px;
    resize: vertical;
    font-family: ui-monospace, Consolas, monospace;
    font-size: 12px;
    line-height: 1.6;
  }

  .chips {
    display: flex;
    gap: 6px;
    margin-top: -6px;
  }

  .chips span {
    padding: 3px 9px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
    font-size: 11px;
    color: var(--muted);
  }

  .chips span.bad {
    color: var(--bad);
    background: rgba(248, 113, 113, 0.08);
  }

  .drop {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
    border: 1px dashed rgba(255, 255, 255, 0.14);
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--muted);
    text-align: left;
    cursor: pointer;
    transition:
      background-color 200ms ease,
      border-color 200ms ease,
      transform 160ms var(--ease-out);
  }

  .drop.over {
    border-color: var(--light);
    background: rgba(255, 255, 255, 0.04);
    transform: scale(1.01);
  }

  @media (hover: hover) and (pointer: fine) {
    .drop:not(:disabled):hover {
      background: rgba(255, 255, 255, 0.03);
    }
  }

  .drop span {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .drop strong {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }

  .drop small {
    font-size: 11px;
    line-height: 1.5;
    color: var(--faint);
  }

  .progress {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: 12px;
    color: var(--muted);
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ok);
    animation: breathe 1.4s var(--ease-in-out) infinite alternate;
  }

  @keyframes breathe {
    from {
      opacity: 0.35;
    }
  }

  .error {
    margin: 0;
    font-size: 12px;
    color: var(--bad);
  }

  .results {
    list-style: none;
    margin: 0;
    padding: 10px 12px;
    max-height: 120px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: 10px;
    font-size: 12px;
  }

  .results li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 0;
    color: var(--muted);
  }

  .results li :global(svg) {
    flex: none;
  }

  .results li.bad :global(svg) {
    color: var(--bad);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: auto;
    padding-top: 6px;
  }

  @media (prefers-reduced-motion: reduce) {
    .marker {
      transition: none;
    }

    .dot,
    .steps li.live i {
      animation: none;
    }

    .drop.over {
      transform: none;
    }
  }
</style>
