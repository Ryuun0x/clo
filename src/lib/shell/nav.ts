import { AppWindow, Cookie, House, Server, Settings, Shirt, Users } from "@lucide/svelte";

export type NavItem = {
  href: string;
  label: string;
  icon: typeof House;
  keywords: string;
};

export const nav: NavItem[] = [
  { href: "/", label: "Farms", icon: House, keywords: "home farm schedule hours private servers keep running drops dashboard scheduler" },
  { href: "/accounts", label: "Accounts", icon: Users, keywords: "accounts add launch filter groups cookies" },
  { href: "/clients", label: "Clients", icon: AppWindow, keywords: "clients running close mute memory cpu fps uptime rejoin queue watcher trackstat relauncher" },
  { href: "/servers", label: "Servers", icon: Server, keywords: "servers server browser public job id ping players spread together join" },
  { href: "/warmer", label: "Warmer", icon: Shirt, keywords: "warmer avatar outfit dress look clothes free items" },
  { href: "/checker", label: "Cookie Checker", icon: Cookie, keywords: "cookie checker validate robux rap spent premium friends email" },
  { href: "/settings", label: "Settings", icon: Settings, keywords: "settings recovery rejoin restart crash frozen stuck afk awake windows tile arrange monitors alerts discord webhook performance fps graphics fflags cpu priority efficiency memory tuner game rules launch delay stopping hotkey shutdown proxies proxy socks security clipboard bridge" },
];
