<script module lang="ts">
  import type { CookieState } from "./store.svelte";

  let query = $state("");
  let filter = $state<CookieState | "all" | "open">("all");
  let group = $state("All");
  let selected = $state(new Set<number>());
</script>

<script lang="ts">
  import { ask } from "../../ui/ask.svelte";
  import PrivacyButton from "../../ui/PrivacyButton.svelte";
  import { Users, RotateCw, UserPlus, Search, CheckCheck, X, GripVertical, Pencil, CircleDollarSign, Rocket, Trash2, Square, Copy, Globe, SlidersHorizontal, ShieldCheck, UserCheck, FileText } from "@lucide/svelte";
  import { accounts, stats, status, checkAccounts, removeAccounts, type Account, setFullQuality, setMain, copyCookies, agreementsOf, agree, openAgreement, type Agreement, browseAs, launchable, labelOf, overrideCount, setGroup, moveAccount, safetyOf } from "./store.svelte";
  import { colorBy, markOf, marks } from "./marks.svelte";
  import AddAccount from "./AddAccount.svelte";
  import { secure } from "./secureRun.svelte";
  import { friends } from "./friendRun.svelte";
  import AccountPanel from "./AccountPanel.svelte";
  import { elsewhere, isOnline, lastOnline } from "./history.svelte";
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { segPill } from "../../ui/segPill";
  import { proxies, proxyLabel, setAccountProxy } from "../proxies/store.svelte";

  let agreeing = $state(false);

  async function assignQuality(e: Event & { currentTarget: HTMLSelectElement }) {
    const value = e.currentTarget.value;
    e.currentTarget.value = "";
    if (value === "") return;
    try {
      if (value === "main" || value === "notMain") {
        const id = value === "main" ? [...selected][0] : null;
        await setMain(id);
        notice = id ? `${labelOf(accounts.find((a) => a.id === id)!)} is MAIN` : "No account is MAIN";
        return;
      }
      const n = await setFullQuality([...selected], value === "full");
      notice = `${n} account${n === 1 ? "" : "s"} ${value === "full" ? "run at full quality" : "follow the performance settings"}`;
    } catch (err) {
      notice = String(err);
    }
  }

  async function browseSelected() {
    const a = accounts.find((x) => x.id === [...selected][0]);
    if (!a) return;
    try {
      await browseAs(a.id);
      notice = `Opened Roblox as ${labelOf(a)}. Close the window when you're done; logging out there signs the account out of Clo too.`;
    } catch (err) {
      notice = String(err);
    }
  }

  async function copyAccounts(picked: Account[]) {
    const what = picked.length === 1 ? `${labelOf(picked[0])}'s cookie` : `${picked.length} cookies`;
    if (picked.length > 1) {
      const sure = await ask({
        title: `Copy ${what}?`,
        text: "Anyone who gets this list can sign in to these accounts. Paste it only into a manager you trust, such as RoALT (Add account, Add many at once).",
        names: picked.map(labelOf),
        yes: "Copy",
      });
      if (!sure) return;
    }
    const copied = `Copied ${what}. Paste now, the clipboard clears shortly.`;
    try {
      notice = copied;
      await copyCookies(picked.map((a) => a.id));
      if (notice === copied) notice = "The clipboard was cleared";
    } catch (err) {
      notice = String(err);
    }
  }

  async function checkAgreements() {
    const picked = [...chosen];
    const waiting: { account: Account; list: Agreement[] }[] = [];
    let failed = 0;
    let problem = "";
    const step = async (a: Account, work: () => Promise<void>) => {
      try {
        await work();
        return true;
      } catch (err) {
        failed++;
        problem = `${labelOf(a)}: ${err}`;
        return !problem.includes("rate limiting");
      }
    };
    agreeing = true;
    try {
      for (const [i, a] of picked.entries()) {
        notice = `Checking agreements, ${i + 1} of ${picked.length}`;
        const on = await step(a, async () => {
          const list = await agreementsOf(a.id);
          if (list.length) waiting.push({ account: a, list });
        });
        if (!on) break;
      }
      if (!waiting.length) {
        notice = failed ? `${failed} couldn't be checked. ${problem}` : "No agreements waiting";
        return;
      }
      const all = waiting.flatMap((w) => w.list);
      const kinds = [...new Map(all.map((x) => [x.displayUrl, x])).values()];
      const sure = await ask({
        title: `${waiting.length} account${waiting.length === 1 ? "" : "s"} must agree to Roblox's update`,
        text: [...new Set(all.map((x) => x.agreementBodyText).filter(Boolean))].join(" ") || "Roblox updated its agreements. Read them before you agree.",
        links: kinds.map((x) => ({ label: x.agreementType.replace(/(?<=[a-z])(?=[A-Z])/g, " "), open: () => openAgreement(x.displayUrl).catch((err) => (notice = String(err))) })),
        names: waiting.map((w) => labelOf(w.account)),
        yes: "Agree",
      });
      if (!sure) {
        notice = "Nothing was agreed to";
        return;
      }
      let agreed = 0;
      for (const [i, w] of waiting.entries()) {
        notice = `Sending your answer, ${i + 1} of ${waiting.length}`;
        const on = await step(w.account, async () => {
          await agree(w.account.id, w.list.map((x) => x.id));
          agreed++;
        });
        if (!on) break;
      }
      notice = `Agreed on ${agreed} account${agreed === 1 ? "" : "s"}${problem ? `. ${problem}` : ""}`;
    } finally {
      agreeing = false;
    }
  }

  async function assignProxy(e: Event & { currentTarget: HTMLSelectElement }) {
    const value = e.currentTarget.value;
    e.currentTarget.value = "";
    if (value === "") return;
    const ids = [...selected];
    try {
      const n = await setAccountProxy(ids, value === "none" ? null : Number(value));
      notice = value === "none" ? `${n} account${n === 1 ? "" : "s"} now connect directly` : `Proxy set for ${n} account${n === 1 ? "" : "s"}`;
    } catch (err) {
      notice = String(err);
    }
  }
  import { target, launcher, launch, cancelLaunches, closeClients, describe, opensApp } from "../launcher/store.svelte";
  import SavedLinks from "../launcher/SavedLinks.svelte";
  import GamePicker from "../launcher/GamePicker.svelte";
  import { statusOf } from "../watcher/store.svelte";
  import { hubOf } from "../bridge/store.svelte";
  import { relauncher, setAutoRejoin, rejoinLabel, retrying } from "../relauncher/store.svelte";

  const filters: { key: CookieState | "all" | "open"; label: string }[] = [
    { key: "all", label: "All" },
    { key: "open", label: "Open" },
    { key: "valid", label: "Valid" },
    { key: "invalid", label: "Invalid" },
    { key: "banned", label: "Banned" },
  ];

  const opened = $derived(accounts.find((a) => a.id === Number(page.url.searchParams.get("open"))));
  const open = (id?: number) => goto(id ? `/accounts?open=${id}` : "/accounts", { replace: true, reset: false });

  let adding = $state(false);
  const chosen = $derived(accounts.filter((a) => selected.has(a.id)));
  const take = (page: { picked: number[]; running: unknown }, list: Account[], href: string) => {
    if (!page.running) page.picked = list.map((a) => a.id);
    goto(href);
  };
  const signedIn = $derived(chosen.filter((a) => a.cookie === "valid"));
  let notice = $state("");

  const s = $derived(stats(accounts));
  const groups = $derived(["All", ...new Set(accounts.map((a) => a.group))]);
  const inGroup = $derived(groups.includes(group) ? group : "All");
  const members = $derived(accounts.filter((a) => a.group === inGroup));
  const shown = $derived(
    accounts.filter(
      (a) =>
        (filter === "all" || (filter === "open" ? launcher.running.includes(a.id) : a.cookie === filter)) &&
        (inGroup === "All" || a.group === inGroup) &&
        `${a.alias} ${a.name} ${a.displayName}`.toLowerCase().includes(query.trim().toLowerCase()),
    ),
  );

  async function refresh() {
    notice = "";
    try {
      const r = await checkAccounts();
      notice = `Checked ${r.valid + r.invalid + r.failed}: ${r.valid} valid, ${r.invalid} invalid${r.failed ? `, ${r.failed} failed` : ""}`;
    } catch (err) {
      notice = String(err);
    }
  }

  async function removeSelected() {
    const ids = [...selected];
    const one = ids.length === 1;
    const sure = await ask({
      title: `Remove ${one ? "this account" : `${ids.length} accounts`}?`,
      text: `Clo deletes ${one ? "its" : "their"} saved sign-in. To use ${one ? "it" : "them"} here later, you'll have to add ${one ? "it" : "them"} again.`,
      names: accounts.filter((a) => selected.has(a.id)).map(labelOf),
      yes: "Remove",
    });
    if (!sure) return;
    try {
      await removeAccounts(ids);
      selected = new Set();
    } catch (err) {
      notice = String(err);
    }
  }

  const closable = $derived(
    accounts.filter((a) => selected.has(a.id) && (launcher.running.includes(a.id) || launcher.waiting.includes(a.id) || relauncher.users[a.userId])).map((a) => a.id),
  );

  let launchNote = $state({ text: "", bad: false });

  let naming = $state<{ ids: number[]; from: string | null; name: string } | null>(null);

  function pickGroup(e: Event & { currentTarget: HTMLSelectElement }) {
    const value = e.currentTarget.value;
    e.currentTarget.value = "";
    if (value === "new:") naming = { ids: [...selected], from: null, name: "" };
    else if (value) saveGroup([...selected], value.slice(3));
  }

  async function saveGroup(ids: number[], name: string) {
    try {
      const n = await setGroup(ids, name);
      notice = `${n} account${n === 1 ? "" : "s"} in ${name.trim()}`;
      if (naming?.from) group = name.trim();
      naming = null;
    } catch (err) {
      notice = String(err);
    }
  }

  function saveNaming(e: SubmitEvent) {
    e.preventDefault();
    if (naming) saveGroup([...naming.ids], naming.name);
  }

  let list = $state<HTMLUListElement>();
  let drag = $state<{ id: number; from: number; to: number; grab: number; dy: number; pitch: number } | null>(null);

  const offsetIn = (clientY: number) => clientY - list!.getBoundingClientRect().top;

  function grabRow(e: PointerEvent & { currentTarget: HTMLElement }, id: number, from: number) {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const row = list!.children[from] as HTMLElement;
    drag = { id, from, to: from, grab: offsetIn(e.clientY), dy: 0, pitch: row.offsetHeight + 6 };
  }

  function dragRow(e: PointerEvent) {
    if (!drag) return;
    const scroller = list!.closest("main");
    if (scroller) {
      const box = scroller.getBoundingClientRect();
      if (e.clientY > box.bottom - 48) scroller.scrollTop += 14;
      else if (e.clientY < box.top + 48) scroller.scrollTop -= 14;
    }
    drag.dy = offsetIn(e.clientY) - drag.grab;
    drag.to = Math.min(shown.length - 1, Math.max(0, drag.from + Math.round(drag.dy / drag.pitch)));
  }

  async function moveRow(id: number, from: number, to: number) {
    if (to === from || to < 0 || to >= shown.length) return;
    const last = to === shown.length - 1;
    const after = accounts.findIndex((a) => a.id === shown[to].id) + 1;
    const before = to < from ? shown[to].id : last ? (accounts[after]?.id ?? null) : shown[to + 1].id;
    try {
      await moveAccount(id, before);
    } catch (err) {
      notice = String(err);
    }
  }

  function dropRow() {
    const d = drag;
    drag = null;
    if (d) moveRow(d.id, d.from, d.to);
  }

  function nudgeRow(e: KeyboardEvent & { currentTarget: HTMLElement }, id: number, from: number) {
    const step = { ArrowUp: -1, ArrowDown: 1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const handle = e.currentTarget;
    moveRow(id, from, from + step).then(() => handle.focus());
  }

  function shift(i: number) {
    if (!drag) return undefined;
    if (i === drag.from) return `translateY(${drag.dy}px)`;
    if (i > drag.from && i <= drag.to) return `translateY(${-drag.pitch}px)`;
    if (i < drag.from && i >= drag.to) return `translateY(${drag.pitch}px)`;
    return "translateY(0)";
  }

  const launchGroup = () => {
    selected = new Set(launchable(members).map((a) => a.id));
    return launchSelected();
  };

  async function launchSelected() {
    launchNote = { text: "", bad: false };
    try {
      const r = await launch([...selected]);
      launchNote = { text: describe(r), bad: r.failed.length > 0 };
    } catch (err) {
      launchNote = { text: String(err), bad: true };
    }
  }

  function toggle(id: number) {
    const next = new Set(selected);
    if (!next.delete(id)) next.add(id);
    selected = next;
  }
</script>

<section class="card page-head">
  <div class="icon-tile"><Users size={20} /></div>
  <div class="title">
    <h1>Accounts</h1>
    <p>{notice || "Manage, filter and launch your accounts"}</p>
  </div>
  <button class="btn-ghost tall" disabled={status.checking || accounts.length === 0} onclick={refresh}>
    <RotateCw size={14} class={status.checking ? "spin" : ""} /> {status.checking ? "Checking..." : "Refresh"}
  </button>
  <button class="btn-light" onclick={() => (adding = true)}><UserPlus size={14} /> Add account</button>
</section>

<section class="card filters">
  <div class="line">
    <label class="search-box">
      <Search size={16} />
      <input placeholder="Search accounts..." bind:value={query} />
    </label>
    <div class="seg" {@attach segPill}>
      {#each filters as f (f.key)}
        <button class={{ active: filter === f.key }} onclick={() => (filter = f.key)}>{f.label}</button>
      {/each}
    </div>
  </div>
  <div class="line actions">
    <span class="label">{selected.size} selected</span>
    <button class="btn-ghost" onclick={() => (selected = new Set(launchable(shown).map((a) => a.id)))}>
      <CheckCheck size={13} /> All
    </button>
    <button class="btn-ghost" onclick={() => (selected = new Set())}><X size={13} /> Clear</button>
    <button class="btn-ghost danger" disabled={selected.size === 0} onclick={removeSelected}>
      <Trash2 size={13} /> Remove
    </button>
    <select class="field proxy-pick" disabled={selected.size === 0} onchange={assignProxy} aria-label="Set proxy for selected accounts">
      <option value="" hidden>Set proxy...</option>
      <option value="none">No proxy</option>
      {#each proxies as p (p.id)}<option value={p.id}>{p.label}</option>{/each}
    </select>
    <select class="field proxy-pick" disabled={selected.size === 0} onchange={assignQuality} aria-label="Set quality for selected accounts">
      <option value="" hidden>Quality...</option>
      <option value="full">Full quality</option>
      <option value="tuned">Follow performance settings</option>
      <option value="main" disabled={selected.size !== 1}>Mark as MAIN</option>
      <option value="notMain">Clear MAIN</option>
    </select>
    <button class="btn-ghost" disabled={selected.size !== 1} onclick={browseSelected} title="Opens Roblox already signed in as this account"><Globe size={13} /> Open in browser</button>
    <button class="btn-ghost" disabled={selected.size === 0} onclick={() => copyAccounts([...chosen])} title="Copies the sign-ins for another manager, then clears the clipboard"><Copy size={13} /> {selected.size > 1 ? "Copy cookies" : "Copy cookie"}</button>
    <button class="btn-ghost" disabled={selected.size === 0} onclick={() => take(secure, chosen, "/email")} title="Add your email and turn on 2-step"><ShieldCheck size={13} /> Email and 2-step</button>
    <button class="btn-ghost" disabled={selected.size === 0 || agreeing} onclick={checkAgreements} title="Finds accounts that must agree to a Roblox update"><FileText size={13} /> Agreements</button>
    <button class="btn-ghost" disabled={signedIn.length < 2} onclick={() => take(friends, signedIn, "/friends")} title="Selected accounts add and accept each other"><UserCheck size={13} /> Make friends</button>
    <select class="field proxy-pick" disabled={selected.size === 0} onchange={pickGroup} aria-label="Put selected accounts in a group">
      <option value="" hidden>Group...</option>
      <option value="new:">New group...</option>
      {#each new Set(["Default", ...groups.slice(1)]) as g (g)}<option value="to:{g}">{g}</option>{/each}
    </select>
  </div>
  <div class="line">
    <span class="label">Group</span>
    <div class="seg small" {@attach segPill}>
      {#each groups as g (g)}
        <button class={{ active: inGroup === g }} onclick={() => (group = g)}>{g}</button>
      {/each}
    </div>
    {#if naming}
      <form class="naming pop" onsubmit={saveNaming}>
        <input class="field" {@attach (n: HTMLInputElement) => n.focus()} maxlength="24" placeholder="Group name" aria-label="Group name" bind:value={naming.name} onkeydown={(e) => e.key === "Escape" && (naming = null)} />
        <button class="btn-ghost" disabled={!naming.name.trim()}>Save</button>
        <button class="btn-ghost" type="button" onclick={() => (naming = null)}>Cancel</button>
      </form>
    {:else if inGroup !== "All"}
      <button class="btn-ghost" onclick={() => (selected = new Set(launchable(members).map((a) => a.id)))}><CheckCheck size={13} /> Select group</button>
      <button class="btn-ghost" disabled={launcher.busy} onclick={launchGroup}><Rocket size={13} /> Launch group ({launchable(members).length})</button>
      <button class="btn-ghost" onclick={() => (naming = { ids: members.map((a) => a.id), from: inGroup, name: inGroup })}><Pencil size={13} /> Rename</button>
    {/if}
  </div>
</section>

<section class="grid">
  <div class="card">
    <div class="list-head">
      <h2 class="card-title">Accounts</h2>
      <div class="head-right"><span class="label">{s.total} · {s.valid} valid</span>
        <span class="label">Color</span>
        <div class="seg small" role="group" aria-label="Color accounts by" {@attach segPill}>
          <button class={{ active: marks.by === "group" }} title="Same color: same group, alias or name" onclick={() => colorBy("group")}>Group</button>
          <button class={{ active: marks.by === "server" }} title="Same color: same server" onclick={() => colorBy("server")}>Server</button>
        </div>
        <PrivacyButton /></div>
    </div>
    {#if shown.length === 0}
      <div class="empty">
        <Users size={22} />
        <strong>{accounts.length === 0 ? "No accounts yet" : "No accounts match"}</strong>
        <span>{accounts.length === 0 ? "Added accounts will show up here." : "Try another filter or search."}</span>
      </div>
    {:else}
      <ul class={["stagger", { dragging: drag }]} bind:this={list}>
        {#each shown as a, i (a.id)}
          <li class={{ picked: selected.has(a.id), held: drag?.id === a.id }} style="--i: {i}" style:--mark={markOf(a)} style:transform={shift(i)}>
            <button
              class="grip"
              aria-label={`Move ${labelOf(a)}, use the up and down arrow keys`}
              title="Drag to move"
              onpointerdown={(e) => grabRow(e, a.id, i)}
              onpointermove={dragRow}
              onpointerup={dropRow}
              onpointercancel={() => (drag = null)}
              onkeydown={(e) => nudgeRow(e, a.id, i)}><GripVertical size={14} /></button>
            <input type="checkbox" id="pick-{a.id}" aria-label={`Select ${labelOf(a)}`} checked={selected.has(a.id)} onchange={() => toggle(a.id)} />
            {#if a.avatarUrl}
              <img class="secret" src={a.avatarUrl} alt="" />
            {:else}
              <div class="avatar"></div>
            {/if}
            <label class="who" for="pick-{a.id}">
              <strong><span class="secret">{a.name}{#if a.alias}{" "}<small>({a.alias})</small>{/if}</span>{#if a.isMain}<em class="main">MAIN</em>{/if}</strong>
              <span><span class={{ online: isOnline(a.userId) }}>{lastOnline(a.userId)}</span> · <span class="secret">{a.displayName}</span>{safetyOf(a) ? ` · ${safetyOf(a)}` : ""}{a.premium ? " · Premium" : ""}{a.proxyId ? ` · via ${proxyLabel(a.proxyId) ?? "proxy"}` : ""}{a.fullQuality && !a.isMain ? " · Full quality" : ""}</span>
            </label>
            {#if launcher.waiting.includes(a.id) && !launcher.running.includes(a.id)}
              <span class="ingame wait pop">Next in line</span>
            {:else if rejoinLabel(a.userId)}
              <span class="ingame wait pop" title={rejoinLabel(a.userId)?.title}>{rejoinLabel(a.userId)?.text}</span>
            {:else if hubOf(a.userId)?.stalled}
              <span class="ingame lost pop" title="No heartbeat from CloverBridge for a minute">Frozen</span>
            {:else if statusOf(a.userId)?.state === "disconnected"}
              <span class="ingame lost pop" title={(statusOf(a.userId) as { reason: string }).reason}>Disconnected</span>
            {:else if statusOf(a.userId) || launcher.running.includes(a.id)}
              <span class="ingame pop" title={hubOf(a.userId) ? "CloverBridge connected" : ""}>In game{hubOf(a.userId) ? " · Hub" : ""}</span>
              {#if hubOf(a.userId)?.fps}
                <span class="fps" title="FPS and 1% low, from CloverBridge">{Math.round(hubOf(a.userId)!.fps!)} <small>/ {Math.round(hubOf(a.userId)!.low ?? 0)}</small></span>
              {/if}
            {:else if elsewhere(a.userId)?.inGame}
              <span class="ingame away pop" title="Opened outside Clo, such as on a cloud phone">In game elsewhere</span>
            {/if}
            <span class="robux"><CircleDollarSign size={12} /> {a.robux.toLocaleString()}</span>
            <span class="state {a.cookie}"><i></i>{a.cookie[0].toUpperCase() + a.cookie.slice(1)}</span>
            <button class="btn-ghost icon tune" aria-label={`Copy ${labelOf(a)}'s cookie`} title="Copy this account's cookie" onclick={() => copyAccounts([a])}><Copy size={14} /></button>
            <button class={["btn-ghost icon tune", { on: overrideCount(a) }]} aria-label={`Open ${labelOf(a)}`} title={overrideCount(a) ? `${overrideCount(a)} own settings` : "Alias, last online and own settings"} onclick={() => open(a.id)}><SlidersHorizontal size={14} /></button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="card launcher">
    <h2 class="card-title">Launcher</h2>
    <GamePicker />
    <label>
      <span class="label">Place ID</span>
      <input class="field" inputmode="numeric" placeholder="Empty: open the Roblox app" bind:value={target.placeId} />
    </label>
    <label>
      <span class="label">Job ID (optional)</span>
      <input class="field" placeholder="Job ID (optional)" bind:value={target.jobId} />
    </label>
    <label>
      <span class="label">VIP link / code (optional)</span>
      <input class="field" placeholder="VIP link, code or @player (optional)" bind:value={target.vip} />
    </label>
    <SavedLinks
      current={target.vip}
      placeId={Number(target.placeId.trim()) || null}
      used={[target.vip.trim()]}
      onpick={(l) => {
        target.vip = target.vip.trim() === l.link ? "" : l.link;
        target.jobId = "";
        if (target.vip && l.placeId) target.placeId = String(l.placeId);
      }}
    />
    <button class="btn-light launch" disabled={selected.size === 0 || launcher.busy} onclick={launchSelected}>
      <Rocket size={14} /> {launcher.busy ? "Launching..." : `Launch selected (${selected.size})`}
    </button>
    {#if launcher.waiting.length || retrying()}<button class="btn-ghost danger" onclick={() => cancelLaunches()}><X size={13} /> Cancel all ({launcher.waiting.length + retrying()})</button>{/if}
    {#if launchNote.text}<p class={["result pop", { bad: launchNote.bad }]} role="status">{launchNote.text}</p>{/if}
    <p class="where">{opensApp() ? "Nothing entered: opens the Roblox app, no game." : target.vip.trim() ? (target.vip.trim().startsWith("@") ? `Joins the server ${target.vip.trim()} is in.` : target.vip.includes("/share?") ? "Joins the server from the share link." : "Joins the VIP server.") : target.jobId.trim() ? "Joins that server." : `Joins ${target.game && String(target.game.placeId) === target.placeId.trim() ? target.game.name : `place ${target.placeId.trim()}`}.`}</p>
    <label class="toggle">
      <input
        type="checkbox"
        role="switch"
        class="switch"
        checked={relauncher.recovery.autoRejoin && relauncher.recovery.restartCrashed}
        onchange={(e) => setAutoRejoin(e.currentTarget.checked)}
      />
      <span>Reopen clients that disconnect, crash or get closed</span>
    </label>
    <button class="btn-ghost" disabled={closable.length === 0} onclick={() => closeClients(closable)}>
      <Square size={13} /> Close selected clients
    </button>
  </div>
</section>

{#if opened}{#key opened.id}<AccountPanel account={opened} onclose={() => open()} />{/key}{/if}
{#if adding}<AddAccount onclose={() => (adding = false)} />{/if}

<style>
  .main {
    margin-left: 8px;
    padding: 1px 6px;
    border-radius: 5px;
    background: rgba(255, 255, 255, 0.08);
    font-size: 10px;
    font-style: normal;
    font-weight: 700;
    letter-spacing: 0.06em;
    color: var(--text);
    vertical-align: 1px;
  }

  .fps {
    font-family: ui-monospace, Consolas, monospace;
    font-size: 12px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .fps small {
    color: var(--faint);
  }

  p {
    margin: 0;
    color: var(--muted);
  }

  .tall {
    height: 36px;
    padding: 0 14px;
    border-radius: var(--radius-sm);
    font-size: 13px;
  }

  .filters {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .actions .label {
    min-width: 72px;
  }

  .actions button {
    white-space: nowrap;
  }

  .search-box {
    flex: 1;
    max-width: 340px;
  }

  .seg.small button {
    height: 26px;
    padding: 0 14px;
    font-size: 12px;
  }

  .grid {
    display: grid;
    grid-template-columns: 1.6fr 1fr;
    gap: 16px;
    align-items: start;
  }

  .list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 12px;
  }

  .list-head .card-title {
    margin: 0;
  }

  .head-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 48px 0;
    color: var(--faint);
  }

  .empty strong {
    color: var(--text);
    font-weight: 600;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 54px;
    padding: 0 8px 0 14px;
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--mark, transparent) 8%, var(--card-inner));
    border: 1px solid var(--line);
    box-shadow: inset 3px 0 0 var(--mark, transparent);
    transition:
      background-color 150ms ease,
      border-color 150ms ease;
  }

  .dragging li {
    transition: transform 160ms var(--ease-out);
  }

  .dragging li.held {
    position: relative;
    z-index: 1;
    border-color: var(--line-strong);
    background: var(--raised);
    transition: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .dragging li {
      transition: none;
    }
  }

  .grip {
    display: grid;
    place-items: center;
    width: 20px;
    height: 32px;
    margin: 0 -6px 0 -8px;
    padding: 0;
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--faint);
    cursor: grab;
    touch-action: none;
  }

  .grip:active {
    cursor: grabbing;
  }

  .naming {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .naming .field {
    width: 160px;
    height: 30px;
  }

  li.picked {
    border-color: var(--accent-line);
    background: var(--accent-soft);
  }

  @media (hover: hover) and (pointer: fine) {
    li:hover:not(.picked) {
      border-color: var(--line-strong);
      background: var(--raised);
    }

    li:hover .tune {
      color: var(--text);
    }
  }

  .tune {
    width: 32px;
    padding: 0;
    justify-content: center;
    color: var(--faint);
  }

  .tune.on {
    color: var(--accent);
    border-color: var(--accent-line);
  }

  img,
  .avatar {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.08);
  }

  .who {
    flex: 1;
    min-width: 0;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .who span {
    font-size: 11px;
    color: var(--faint);
  }

  .who > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .who strong span {
    font-size: 13px;
    color: var(--text);
  }

  .who strong small {
    font-size: 12px;
    font-weight: 500;
    color: var(--muted);
  }

  .who .online {
    color: var(--accent);
  }

  .state i {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 5px;
    border-radius: 50%;
    background: var(--faint);
  }

  .ingame {
    font-size: 11px;
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.12);
    color: var(--light);
  }

  .proxy-pick {
    width: auto;
    height: 30px;
    padding: 0 8px;
    font-size: 12px;
  }

  .ingame.away {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .ingame.wait {
    background: rgba(245, 176, 65, 0.16);
    color: var(--warn);
  }

  .launcher .toggle {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 10px;
    font-size: 12px;
    color: var(--muted);
    cursor: pointer;
  }

  .ingame.lost {
    background: rgba(240, 110, 110, 0.16);
    color: var(--bad);
  }

  .robux {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--muted);
    font-size: 12px;
  }

  .state {
    font-size: 11px;
    font-weight: 500;
  }

  .state.valid i {
    background: var(--ok);
  }

  .state.invalid i {
    background: var(--warn);
  }

  .state.banned i {
    background: var(--bad);
  }

  .launcher {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .launcher label {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .launch {
    align-self: flex-start;
    margin-top: 4px;
  }

  .result {
    margin: -4px 0 0;
    font-size: 12px;
    color: var(--good, #3ecf8e);
  }

  .result.bad {
    color: var(--bad);
  }

  .where {
    margin: -4px 0 0;
    font-size: 11px;
    color: var(--faint);
  }
</style>
