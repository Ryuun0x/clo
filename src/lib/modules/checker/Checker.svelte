<script module lang="ts">
  type Report = {
    id: number; userId: number; name: string; displayName: string; avatarUrl: string | null; state: string | null;
    robux: number | null; premium: boolean | null; created: string | null; spent: number | null; friends: number | null;
    followers: number | null; rap: number | null; limiteds: number | null; emailVerified: boolean | null; error: string | null;
  };

  let tab = $state("combined");
  let reports = $state<Report[]>([]);
  let checking = $state(false);
  let notice = $state("");
  let open = $state<number | null>(null);
</script>

<script lang="ts">
  import Count from "../../ui/Count.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { Cookie, CircleCheck, CircleX, CircleDollarSign, Gem, ShoppingBag, Crown, ChevronDown } from "@lucide/svelte";
  import { segPill } from "../../ui/segPill";

  type Module = "profile" | "economy" | "social" | "inventory" | "security";

  const all: Module[] = ["profile", "economy", "social", "inventory", "security"];
  const tabs: { id: string; label: string; modules: Module[] }[] = [
    { id: "combined", label: "Combined", modules: all },
    { id: "profile", label: "Profile", modules: ["profile"] },
    { id: "economy", label: "Economy", modules: ["economy"] },
    { id: "social", label: "Social", modules: ["social"] },
    { id: "inventory", label: "Inventory", modules: ["inventory"] },
    { id: "security", label: "Security", modules: ["security"] },
  ];


  const fmt = new Intl.NumberFormat(undefined, { notation: "compact", maximumFractionDigits: 1 });
  const n = (v: number | null | undefined) => (v == null ? "—" : fmt.format(v));
  const sum = (key: "robux" | "rap" | "spent") => {
    const vals = reports.map((r) => r[key]).filter((v): v is number => v != null);
    return vals.length ? vals.reduce((a, b) => a + b, 0) : null;
  };

  const valid = $derived(reports.filter((r) => r.state === "valid").length);
  const compact = (v: number) => fmt.format(Math.round(v));
  const tiles = $derived<{ label: string; value: number | null; icon: typeof Cookie; format?: (n: number) => string }[]>([
    { label: "Valid", value: valid, icon: CircleCheck },
    { label: "Invalid", value: reports.filter((r) => r.state === "invalid" || r.state === "banned").length, icon: CircleX },
    { label: "Total Robux", value: sum("robux"), icon: CircleDollarSign, format: compact },
    { label: "Total RAP", value: sum("rap"), icon: Gem, format: compact },
    { label: "Spent (past year)", value: sum("spent"), icon: ShoppingBag, format: compact },
    { label: "Premium", value: reports.filter((r) => r.premium).length, icon: Crown },
  ]);

  async function run() {
    checking = true;
    notice = "";
    try {
      reports = await invoke<Report[]>("checker_run", { modules: tabs.find((t) => t.id === tab)!.modules });
      notice = `Checked ${reports.length} account${reports.length === 1 ? "" : "s"}: ${valid} valid.`;
    } catch (err) {
      notice = String(err);
    } finally {
      checking = false;
    }
  }

  const yes = (v: boolean | null) => (v == null ? "—" : v ? "Yes" : "No");
  const date = (s: string | null) => (s ? new Date(s).toLocaleDateString() : "—");
  const details = (r: Report) =>
    [
      ["Profile", [["Roblox ID", String(r.userId)], ["Display name", r.displayName], ["Joined", date(r.created)]]],
      ["Economy", [["Robux", n(r.robux)], ["Premium", yes(r.premium)], ["Spent (past year)", n(r.spent)]]],
      ["Social", [["Friends", n(r.friends)], ["Followers", n(r.followers)]]],
      ["Inventory", [["RAP", n(r.rap)], ["Limiteds", n(r.limiteds)]]],
      ["Security", [["Email verified", yes(r.emailVerified)]]],
    ] as [string, [string, string][]][];
</script>

<section class="card page-head">
  <div class="icon-tile"><Cookie size={20} /></div>
  <div class="title">
    <h1>Cookie Checker</h1>
    <p aria-live="polite">{notice || "Check every saved account's cookie, Robux, RAP and more"}</p>
  </div>
  <button class="btn-light" disabled={checking} onclick={run}><CircleCheck size={14} /> {checking ? "Checking..." : "Check cookies"}</button>
</section>

<section class="tiles stagger">
  {#each tiles as t, i (t.label)}
    <div class="card tile" style="--i: {i}">
      <div class="label">{t.label}</div>
      <t.icon size={14} class="tile-icon" />
      <strong><Count value={t.value} format={t.format} /></strong>
    </div>
  {/each}
</section>

<section class="card modules">
  <div>
    <h2 class="card-title">Check modules</h2>
    <p>What to fetch for each account</p>
  </div>
  <div class="seg" {@attach segPill}>
    {#each tabs as t (t.id)}
      <button class={{ active: tab === t.id }} onclick={() => (tab = t.id)}>{t.label}</button>
    {/each}
  </div>
</section>

<section class="card">
  <div class="results-head">
    <h2 class="card-title">Results</h2>
    <span class="label">{reports.length} checked</span>
  </div>
  {#each reports as r (r.id)}
    <div class="result">
      <button class="summary" aria-expanded={open === r.id} onclick={() => (open = open === r.id ? null : r.id)}>
        {#if r.avatarUrl}<img class="secret" src={r.avatarUrl} alt="" />{:else}<span class="face"></span>{/if}
        <span class="who secret"><strong>{r.displayName || r.name}</strong><small>@{r.name}</small></span>
        {#if r.robux != null}<span class="pill">R$ {n(r.robux)}</span>{/if}
        {#if r.rap != null}<span class="pill">RAP {n(r.rap)}</span>{/if}
        <span class={["pill", "state", r.state]}>{r.state ?? "unchecked"}</span>
        <ChevronDown size={14} class="chev" />
      </button>
      {#if open === r.id}
        <div class="details pop">
          {#if r.error}<p class="err">{r.error}</p>{/if}
          {#each details(r) as [title, rows] (title)}
            <div class="box">
              <div class="label">{title}</div>
              {#each rows as [k, v] (k)}<div class="kv"><span>{k}</span><strong>{v}</strong></div>{/each}
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {:else}
    <p class="empty">Press Check cookies to check every saved account.</p>
  {/each}
</section>

<style>
  .tiles {
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
  }

  .modules {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
  }

  .modules p {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--muted);
  }

  .results-head {
    display: flex;
    justify-content: space-between;
    margin-bottom: 10px;
  }

  .result {
    border-radius: var(--radius-sm);
    background: var(--card-inner);
    margin-top: 8px;
  }

  .summary {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 10px 14px;
    border: 0;
    background: none;
    text-align: left;
  }

  .summary img,
  .face {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    background: var(--field);
  }

  .who {
    flex: 1;
    display: flex;
    flex-direction: column;
  }

  .who small {
    font-size: 11px;
    color: var(--faint);
  }

  .pill {
    padding: 3px 9px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.06);
    font-size: 11px;
    font-weight: 600;
  }

  .state {
    text-transform: capitalize;
  }

  .state.valid {
    background: var(--light);
    color: var(--on-light);
  }

  .state.invalid,
  .state.banned {
    color: var(--bad);
  }

  .summary :global(.chev) {
    color: var(--faint);
    transition: rotate 200ms var(--ease-out);
  }

  .summary[aria-expanded="true"] :global(.chev) {
    rotate: 180deg;
  }

  .details {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 10px;
    padding: 0 14px 14px;
  }

  .box {
    padding: 10px 12px;
    border-radius: 10px;
    background: rgba(0, 0, 0, 0.2);
  }

  .kv {
    display: flex;
    justify-content: space-between;
    margin-top: 6px;
    font-size: 12px;
    color: var(--muted);
  }

  .kv strong {
    color: var(--text);
  }

  .err {
    grid-column: 1 / -1;
    margin: 0;
    color: var(--bad);
    font-size: 12px;
  }

  .empty {
    margin: 0;
    padding: 14px 0;
    font-size: 12px;
    color: var(--faint);
  }
</style>
