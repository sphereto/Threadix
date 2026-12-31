/** The extension a Chrome Web Store page is about, or null. The backend checks the address again. */
export function storeExtension(url: string): string | null {
  const m = /^https:\/\/(?:chromewebstore\.google\.com|chrome\.google\.com\/webstore)\/detail\/(?:[^/?#]+\/)?([a-p]{32})(?=[/?#]|$)/.exec(url);
  return m ? m[1] : null;
}

/** What an extension may do, in words. Anything not listed here is left out of the summary, not hidden: the count says so. */
const MEANS: Record<string, string> = {
  tabs: "See the addresses and titles of your tabs",
  history: "Read and change your history",
  bookmarks: "Read and change bookmarks",
  cookies: "Read and change cookies",
  downloads: "Manage downloads",
  clipboardRead: "Read what you copy",
  webRequest: "See the requests pages make",
  declarativeNetRequest: "Block requests on pages",
  declarativeNetRequestWithHostAccess: "Block requests on pages",
  scripting: "Run its own code in pages",
  userScripts: "Run its own code in pages",
  nativeMessaging: "Talk to programs on this computer",
  debugger: "Take full control of pages",
  proxy: "Change how you connect to the internet",
};

export function describeAccess(permissions: string[], sites: string[]): string[] {
  const all = sites.some((s) => s === "<all_urls>" || /^(\*|https?):\/\/\*\/\*?$/.test(s));
  const out: string[] = [];
  if (all) out.push("Read and change everything on every site");
  else if (sites.length) {
    const hosts = [...new Set(sites.map((s) => s.replace(/^[^:]+:\/\//, "").replace(/\/.*$/, "").replace(/^\*\./, "")))];
    out.push(`Read and change pages on ${hosts.slice(0, 3).join(", ")}${hosts.length > 3 ? ` and ${hosts.length - 3} more` : ""}`);
  }
  for (const p of permissions) if (MEANS[p] && !out.includes(MEANS[p])) out.push(MEANS[p]);
  return out;
}
