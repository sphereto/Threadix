/** Mirrors `Status` in src-tauri/src/update.rs. */
export interface Update {
  step: "idle" | "checking" | "downloading" | "ready" | "available" | "current" | "failed";
  version: string | null;
  percent: number;
  message: string | null;
  page: string;
  automatic: boolean;
  updated: boolean;
}

/** What a restart would cost, if anything. Ordinary tabs come back by themselves. */
export function lostByRestart(downloads: number, privateTabs: number): string | null {
  const parts = [];
  if (downloads) parts.push(downloads === 1 ? "stop a download" : `stop ${downloads} downloads`);
  if (privateTabs) parts.push(privateTabs === 1 ? "close a private tab" : `close ${privateTabs} private tabs`);
  return parts.length ? `Restarting will ${parts.join(" and ")}. Press Restart again to go on.` : null;
}

/** One line on where things stand, for Settings. */
export function updateText(u: Update | null): string {
  if (!u) return "";
  switch (u.step) {
    case "checking": return "Looking for a new version…";
    case "downloading": return `Downloading ${u.version}… ${u.percent}%`;
    case "ready": return `Version ${u.version} is ready. It is installed when Threadix next starts.`;
    case "available": return `${u.message ? `${u.message}. ` : ""}Version ${u.version} can be downloaded from its page.`;
    case "current": return "This is the newest version.";
    case "failed": return `${u.message ?? "Something went wrong"}.`;
    default: return u.automatic ? "New versions are downloaded in the background." : "This copy can look for new versions, but you install them yourself.";
  }
}
