import { AppWindow, ChartNoAxesColumn, Cookie, House, MousePointerClick, Server, Settings, ShieldCheck, Shirt, UserCheck, Users } from "@lucide/svelte";

export type NavItem = {
  href: string;
  label: string;
  icon: typeof House;
  keywords: string;
};

export const nav: NavItem[] = [
  { href: "/", label: "Farms", icon: House, keywords: "home farm schedule hours private servers keep running drops scheduler" },
  { href: "/dashboard", label: "Dashboard", icon: ChartNoAxesColumn, keywords: "dashboard inventory gems currency resources items heroes gear pets summons history earnings" },
  { href: "/accounts", label: "Accounts", icon: Users, keywords: "accounts add launch filter groups cookies" },
  { href: "/email", label: "Email and 2-step", icon: ShieldCheck, keywords: "email verify 2-step two step 2fa security password protect hacked" },
  { href: "/friends", label: "Friends", icon: UserCheck, keywords: "friends add accept each other request" },
  { href: "/clients", label: "Clients", icon: AppWindow, keywords: "clients running close mute memory cpu fps uptime rejoin queue watcher trackstat relauncher" },
  { href: "/sync", label: "Click Sync", icon: MousePointerClick, keywords: "click sync mirror repeat same mouse all windows multi" },
  { href: "/servers", label: "Servers", icon: Server, keywords: "servers server browser public job id ping players spread together join" },
  { href: "/warmer", label: "Warmer", icon: Shirt, keywords: "warmer avatar outfit dress look clothes free items random play games" },
  { href: "/checker", label: "Cookie Checker", icon: Cookie, keywords: "cookie checker validate robux rap spent premium friends email" },
  { href: "/settings", label: "Settings", icon: Settings, keywords: "settings recovery rejoin restart crash frozen stuck afk awake windows tile arrange monitors alerts discord webhook performance fps graphics fflags cpu priority efficiency memory tuner game rules launch delay stopping hotkey shutdown proxies proxy socks security clipboard bridge" },
];
