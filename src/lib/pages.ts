/** Threadix's own pages: one name, icon and description each, used by tabs, the address bar and the overview. */
import type { IconName } from "../components/Icon";
import type { TabKind } from "../types.ts";

export interface PageInfo {
  title: string;
  icon: IconName;
  hint: string;
}

export const PAGES: Record<Exclude<TabKind, "web">, PageInfo> = {
  newtab: { title: "New Tab", icon: "home", hint: "Clock, weather, recent pages and your shortcuts" },
  overview: { title: "Overview", icon: "grid", hint: "Every Threadix page in one place" },
  history: { title: "History", icon: "history", hint: "Pages you have visited, by day" },
  downloads: { title: "Downloads", icon: "download", hint: "Files you have saved" },
  extensions: { title: "Extensions", icon: "puzzle", hint: "Add an ad blocker or a password manager" },
  settings: { title: "Settings", icon: "gear", hint: "Looks, privacy, lock, shortcuts and site data" },
  workstation: { title: "AI panes", icon: "split", hint: "Ask several assistants side by side" },
};

/** Parts of Settings worth reaching directly. */
export const SETTINGS_LINKS: { section: string; title: string; icon: IconName }[] = [
  { section: "appearance", title: "Appearance", icon: "gear" },
  { section: "privacy", title: "Privacy and security", icon: "lock" },
  { section: "bookmarks", title: "Bookmarks", icon: "star" },
  { section: "shortcuts", title: "Shortcuts", icon: "link" },
  { section: "sitedata", title: "Site data", icon: "trash" },
  { section: "permissions", title: "Site permissions", icon: "globe" },
];
