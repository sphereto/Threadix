import diagDefaults from "./diag-defaults.json";
import powerDefaults from "./power-defaults.json";
export type Theme = "oled" | "dim" | "light";
export type Density = "comfortable" | "compact";
export type EngineId = "duckduckgo" | "brave" | "google" | "bing";

export interface Settings {
  theme: Theme;
  accent: string;
  density: Density;
  blockTrackers: boolean;
  clearOnExit: boolean;
  forgetLoginsOnExit: boolean; // T05
  autoLockMinutes: number; // T07: 0 = never, as for the two below
  lockWaitMinutes: number; // T07: how long a failing save holds the idle lock back, 0 = lock at once
  suspendAfterMinutes: number;
  unloadAfterMinutes: number;
  diagLogKilobytes: number; // T07: size limit of the event log, 0 = no log
  sendDnt: boolean;
  recordHistory: boolean;
  monitorOn: boolean; // background monitoring (diagnostic files)
  monitorLevel: "error" | "warn" | "all";
  monitorCapMb: number;
  bookmarksBar: boolean;
  zoom: Record<string, number>; // page zoom by host
  weatherOk: boolean; // asked once before the first weather or place search
  paneCount: 2 | 3 | 4;
  syncScroll: boolean;
  autoUpdate: boolean; // look for new versions and download them
  searchEngine: EngineId;
  searchSuggestions: boolean; // ask Google for suggestions while typing in the address bar
  startup: "restore" | "newtab" | "page";
  startUrl: string;
  userName: string;
  weather: { city: string; lat: number; lon: number; unit: "c" | "f" } | null;
  tiles: { mail: string; calendar: string; docs: string; repos: string };
  downloadDir: string | null;
}

export const ACCENTS = ["#7f1d2d", "#a9b4ff", "#d4a27f", "#7fd1b0", "#e6a1c0", "#e0cf8a"] as const;

export const DEFAULT_SETTINGS: Settings = {
  theme: "oled",
  accent: ACCENTS[0],
  density: "comfortable",
  blockTrackers: true,
  clearOnExit: false,
  forgetLoginsOnExit: false,
  ...powerDefaults,
  ...diagDefaults,
  sendDnt: true,
  recordHistory: true,
  monitorOn: true,
  monitorLevel: "all",
  monitorCapMb: 50,
  bookmarksBar: true,
  weatherOk: false,
  zoom: {},
  paneCount: 3,
  syncScroll: false,
  autoUpdate: true,
  searchEngine: "google",
  searchSuggestions: true,
  startup: "restore",
  startUrl: "",
  userName: "",
  weather: null,
  tiles: {
    mail: "https://mail.google.com",
    calendar: "https://calendar.google.com",
    docs: "https://docs.google.com",
    repos: "https://github.com/pulls",
  },
  downloadDir: null,
};

export type TabKind = "newtab" | "web" | "settings" | "downloads" | "history" | "extensions" | "overview" | "workstation";

export interface Pane {
  id: string;
  provider: string;
  url: string;
  title?: string;
  /** relative width weight (flex-grow) */
  w: number;
}

export interface WorkstationState {
  panes: Pane[];
  draft: string;
  /** pane ids excluded from the broadcast */
  off: string[];
}

export interface Tab {
  pinned?: boolean;
  muted?: boolean;
  id: string;
  kind: TabKind;
  url: string;
  title: string;
  favicon?: string;
  loading: boolean;
  canBack: boolean;
  canFwd: boolean;
  /** last URL a page actually finished loading — restored when a navigation turns into a download */
  settledUrl?: string;
  ws?: WorkstationState;
  /** settings page: section to scroll to */
  section?: string;
}

export interface ClosedTab {
  kind: TabKind;
  url: string;
  title: string;
  ws?: WorkstationState;
  /** its place in the strip, to go back to */
  at?: number;
  pinned?: boolean;
}

export interface Bookmark {
  id: string;
  title: string;
  url: string;
  /** brand colour used when no favicon has loaded */
  color?: string;
  folder?: string;
  /** the site's icon: from an imported file, or from the last visit */
  icon?: string;
}

export interface HistoryEntry {
  url: string;
  title: string;
  ts: number;
  visits: number;
}

export interface Notice {
  id: string;
  title: string;
  ts: number;
  kind: "download" | "info" | "error";
  /** optional URL / internal link opened on click */
  href?: string;
}

export interface Shortcut {
  id: string;
  title: string;
  url: string;
}

export interface Download {
  id: string;
  name: string;
  path: string;
  url: string;
  host: string;
  state: "progress" | "done" | "failed";
  bytes: number;
  total: number | null;
  speed: number;
  started: number;
  finished: number | null;
  error: string | null;
  paused?: boolean;
  /** the file is no longer where it was saved */
  missing?: boolean;
}

export interface DayUsage {
  online: number; // seconds the window was focused
  trackers: number;
}
