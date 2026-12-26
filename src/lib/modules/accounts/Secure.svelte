<script lang="ts">
  import { onMount } from "svelte";
  import { Check, Globe, KeyRound, Mail, MailCheck, RotateCw, ShieldCheck, Square } from "@lucide/svelte";
  import Avatar from "./Avatar.svelte";
  import { accounts, browseAs, labelOf, type Account } from "./store.svelte";
  import { chosen, enter, needsEmail, needsTwoStep, run, secure, stop } from "./secureRun.svelte";

  const list = $derived(chosen());
  const share = (test: (a: Account) => boolean) => list.filter(test).length;
  const has = (a: Account) => a.email === "unverified" || a.email === "verified";
  const steps = $derived([
    { label: "Email added", icon: Mail, n: share(has) },
    { label: "Email verified", icon: MailCheck, n: share((a) => a.email === "verified") },
    { label: "2-step on", icon: KeyRound, n: share((a) => !!a.twoStep) },
  ]);
  const toAdd = $derived(list.filter(needsEmail));
  const toLock = $derived(list.filter(needsTwoStep));
  const waiting = $derived(share((a) => a.email === "unverified"));

  onMount(enter);
  $effect(() => {
    if (!secure.picked.length && accounts.length && !touched) secure.picked = accounts.filter((a) => a.cookie === "valid").map((a) => a.id);
  });
  let touched = false;

  function toggle(id: number) {
    touched = true;
    secure.picked = secure.picked.includes(id) ? secure.picked.filter((x) => x !== id) : [...secure.picked, id];
  }

  function pickAll(on: boolean) {
    touched = true;
    secure.picked = on ? accounts.map((a) => a.id) : [];
  }

  function say(a: Account) {
    const line = secure.lines[a.id];
    if (secure.current === a.id) return { text: { check: "Checking", email: "Adding your email", twoStep: "Turning on 2-step" }[secure.running ?? "check"], tone: "now" };
    if (line?.text && !["sent", "verified", "on"].includes(line.outcome ?? "")) return { text: line.text, tone: "warn" };
    if (a.twoStep) return { text: "Protected", tone: "good" };
    if (a.email === "verified") return { text: "Ready for 2-step", tone: "" };
    if (a.email === "unverified") return { text: "Open the link in your inbox", tone: "warn" };
    return { text: a.email === "none" ? "No email" : "Not checked yet", tone: "" };
  }

  async function browse(a: Account) {
    try {
      await browseAs(a.id);
      secure.notice = "In the browser window, open Settings and finish it there. Then press Check again.";
    } catch (err) {
      secure.notice = String(err);
    }
  }
</script>

<section class="card page-head">
  <div class="icon-tile"><ShieldCheck size={20} /></div>
  <div class="title">
    <h1>Email and 2-step</h1>
    <p aria-live="polite">{secure.notice || (waiting ? `${waiting} waiting for you to open the link in your inbox` : "Protect your accounts with your email")}</p>
  </div>
  <button class="btn-ghost tall" disabled={!!secure.running || !list.length} onclick={() => run("check", list)}><RotateCw size={13} /> Check again</button>
</section>

<section class="steps">
  {#each steps as s, i (s.label)}
    <div class={["card", "step", { full: list.length > 0 && s.n === list.length }]}>
      <div class="top"><s.icon size={16} /><span>{i + 1}. {s.label}</span>{#if list.length > 0 && s.n === list.length}<Check size={15} />{/if}</div>
      <strong>{s.n} <small>of {list.length}</small></strong>
      <div class="bar"><i style="transform: scaleX({list.length ? s.n / list.length : 0})"></i></div>
    </div>
  {/each}
</section>

<form class="card form" onsubmit={(e) => (e.preventDefault(), run("email", toAdd))}>
  <label>
    <span class="label">Your email</span>
    <input class="field secret" type="email" required autocomplete="off" spellcheck="false" disabled={!!secure.running} placeholder="you@example.com" bind:value={secure.email} />
  </label>
  <label>
    <span class="label">Password they share (optional)</span>
    <input class="field" type="password" autocomplete="off" disabled={!!secure.running} bind:value={secure.shared} />
  </label>
  {#if secure.running}
    <span class="count">{secure.done} of {secure.total}</span>
    <button type="button" class="btn-light" onclick={stop}><Square size={13} /> Stop</button>
  {:else}
    <button class="btn-ghost tall" disabled={!toAdd.length || !secure.email.trim()}><Mail size={13} /> Add email to {toAdd.length}</button>
    <button type="button" class="btn-light" disabled={!toLock.length} onclick={() => run("twoStep", toLock)}><KeyRound size={13} /> Turn on 2-step for {toLock.length}</button>
  {/if}
  <p>Passwords go to Roblox only. Clo doesn't save them. After 2-step is on, signing in needs a code from your email.</p>
</form>

<section class="card people">
  <header>
    <h2 class="card-title">Accounts</h2>
    <button class="btn-ghost" disabled={!!secure.running} onclick={() => pickAll(true)}>All</button>
    <button class="btn-ghost" disabled={!!secure.running} onclick={() => pickAll(false)}>Clear</button>
  </header>
  <ul>
    {#each accounts as a (a.id)}
      {const on = $derived(secure.picked.includes(a.id))}
      {const s = $derived(say(a))}
      {const ticks = $derived([has(a), a.email === "verified", !!a.twoStep])}
      <li class={{ off: !on, now: secure.current === a.id }}>
        <label class="who">
          <input type="checkbox" checked={on} disabled={!!secure.running} onchange={() => toggle(a.id)} />
          <Avatar src={a.avatarUrl} />
          <span><strong class="secret">{labelOf(a)}</strong><small class={s.tone}>{s.text}</small></span>
        </label>
        {#if on && secure.lines[a.id]?.outcome === "needsCheck"}
          <button class="btn-ghost" onclick={() => browse(a)}><Globe size={13} /> Open in browser</button>
        {:else if on && !a.twoStep}
          <input class="field" type="password" autocomplete="off" disabled={!!secure.running} placeholder={secure.shared ? "Same password" : "Its password"} aria-label={`Password of ${labelOf(a)}`} bind:value={() => secure.passwords[a.id] ?? "", (v) => (secure.passwords[a.id] = v)} />
        {/if}
        <ol aria-label={`${ticks.filter(Boolean).length} of 3 steps done`}>
          {#each steps as step, i (step.label)}
            <li class={{ done: ticks[i] }} title={step.label}><step.icon size={13} /></li>
          {/each}
        </ol>
      </li>
    {/each}
  </ul>
</section>

<style>
  .steps {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 16px;
  }

  .step {
    display: grid;
    gap: 10px;
    padding: 16px 18px;
    transition: border-color 200ms ease;
  }

  .top {
    display: flex;
    gap: 8px;
    align-items: center;
    font-size: 13px;
    color: var(--muted);
  }

  .top span {
    flex: 1;
  }

  .step strong {
    font-size: 24px;
  }

  .step small {
    font-size: 13px;
    font-weight: 400;
    color: var(--muted);
  }

  .full {
    border-color: var(--accent-line);
  }

  .full .top {
    color: var(--ok);
  }

  .bar {
    height: 5px;
    overflow: hidden;
    border-radius: 9px;
    background: var(--field);
  }

  .bar i {
    display: block;
    height: 100%;
    border-radius: 9px;
    background: var(--accent);
    transform-origin: left;
    transition: transform 280ms var(--ease-out);
  }

  .form {
    display: grid;
    grid-template-columns: 1fr 1fr auto auto;
    gap: 12px;
    align-items: end;
    padding: 18px;
  }

  .form label {
    display: grid;
    gap: 6px;
  }

  .form button,
  .count {
    height: 38px;
  }

  .count {
    display: grid;
    place-items: center;
    font-size: 13px;
    color: var(--muted);
  }

  .form p {
    grid-column: 1 / -1;
    margin: 0;
    font-size: 12px;
    color: var(--faint);
  }

  .people {
    padding: 18px;
  }

  header {
    display: flex;
    gap: 8px;
    align-items: center;
    margin-bottom: 12px;
  }

  header h2 {
    flex: 1;
    margin: 0;
  }

  ul,
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  ul {
    display: grid;
    gap: 6px;
  }

  ul > li {
    display: flex;
    gap: 14px;
    align-items: center;
    min-height: 56px;
    padding: 8px 14px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--card-inner);
    transition:
      border-color 200ms ease,
      opacity 200ms ease;
  }

  .off {
    opacity: 0.5;
  }

  ul > .now {
    border-color: var(--accent);
  }

  .who {
    display: flex;
    flex: 1;
    gap: 12px;
    align-items: center;
    min-width: 0;
    cursor: pointer;
  }

  .who span {
    display: grid;
    gap: 2px;
    min-width: 0;
  }

  .who small {
    color: var(--muted);
  }

  .who .good,
  .who .now {
    color: var(--ok);
  }

  .who .warn {
    color: var(--warn);
  }

  li .field {
    width: 170px;
  }

  ol {
    display: flex;
  }

  ol li {
    display: grid;
    position: relative;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 1px solid var(--line-strong);
    border-radius: 50%;
    color: var(--faint);
    transition:
      background-color 200ms ease,
      color 200ms ease;
  }

  ol li + li {
    margin-left: 18px;
  }

  ol li + li::before {
    position: absolute;
    right: 100%;
    width: 18px;
    height: 2px;
    margin-right: 1px;
    background: var(--line-strong);
    content: "";
  }

  ol .done {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }

  ol li.done::before {
    background: var(--accent);
  }

  @media (max-width: 1050px) {
    .form {
      grid-template-columns: 1fr 1fr;
    }
  }
</style>
