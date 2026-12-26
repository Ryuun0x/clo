type Named = { id: number; name: string; alias: string; group: string };
type Held = Map<string, string>;

const COLORS = ["#338ced", "#e76624", "#00a888", "#d28e05", "#e24d8b", "#9887ef", "#0aac23", "#eb6263"];

export function colorSets<T extends { id: number }>(items: T[], key: (item: T) => string, held: Held) {
  const sets = Map.groupBy(items, key);
  sets.delete("");
  const colored = [...sets]
    .filter(([, list]) => list.length > 1)
    .sort(([a, x], [b, y]) => y.length - x.length || a.localeCompare(b))
    .slice(0, COLORS.length)
    .sort(([a], [b]) => a.localeCompare(b));
  const names = new Set(colored.map(([name]) => name));
  for (const name of held.keys()) if (!names.has(name)) held.delete(name);
  const free = COLORS.filter((c) => ![...held.values()].includes(c));
  for (const name of names) if (!held.has(name)) held.set(name, free.shift()!);
  return new Map(colored.flatMap(([name, list]) => list.map((item) => [item.id, held.get(name)!] as const)));
}

export function markColors<T extends Named>(accounts: T[], held: Held) {
  const shared = (key: (a: T) => string) => {
    const found = Map.groupBy(accounts, key);
    return (a: T) => (key(a) && found.get(key(a))!.length > 1 ? key(a) : "");
  };
  const byGroup = shared((a) => (a.group === "Default" ? "" : `group ${a.group}`));
  const byAlias = shared((a) => a.alias && `alias ${a.alias.toLowerCase()}`);
  const byName = shared((a) => `name ${a.name.toLowerCase().replace(/[\d_]+$/, "")}`);
  return colorSets(accounts, (a) => byGroup(a) || byAlias(a) || byName(a), held);
}

export function aliasGroups<T extends { alias: string }>(accounts: T[]) {
  const sets = Map.groupBy(accounts, (a) => a.alias.trim().toLowerCase());
  const alone = (key: string, list: T[]) => key === "" || list.length === 1;
  const shared = [...sets]
    .filter(([key, list]) => !alone(key, list))
    .sort(([a], [b]) => a.localeCompare(b, undefined, { numeric: true }))
    .map(([key, list]) => ({ key, name: list[0].alias.trim(), accounts: list }));
  const rest = accounts.filter((a) => alone(a.alias.trim().toLowerCase(), sets.get(a.alias.trim().toLowerCase())!));
  if (rest.length) shared.push({ key: "", name: shared.length ? "Others" : "Accounts", accounts: rest });
  return shared;
}
