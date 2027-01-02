import type { Persisted } from "../state/store";

/** The backend refuses a larger value (MAX_VALUE_BYTES in store.rs). A little under it. */
export const MAX_SAVED_BYTES = 15 * 1024 * 1024;

const tooBig = (json: string, max: number) => json.length * 3 > max && new TextEncoder().encode(json).length > max;

/**
 * What is saved, as text that is never refused for its size: refused once, it would be refused for ever, and
 * everything since would be lost at the next start. The icons go first (they come back), then the oldest history.
 */
export function savedText(p: Persisted, max = MAX_SAVED_BYTES): string {
  let json = JSON.stringify(p);
  if (!tooBig(json, max)) return json;
  let slim: Persisted = {
    ...p,
    tabs: p.tabs.map((t) => ({ ...t, favicon: undefined })),
    bookmarks: p.bookmarks.map((b) => ({ ...b, icon: undefined })),
  };
  json = JSON.stringify(slim);
  while (tooBig(json, max) && slim.history.length) {
    slim = { ...slim, history: slim.history.slice(0, slim.history.length >> 1) };
    json = JSON.stringify(slim);
  }
  return json;
}
