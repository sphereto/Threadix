export interface Imported {
  url: string;
  title: string;
  folder?: string;
  icon?: string;
}

const ENTITIES: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " " };
const decode = (s: string) =>
  s
    .replace(/&(?:(amp|lt|gt|quot|apos|nbsp)|#(\d{1,7})|#x([0-9a-f]{1,6}));/gi, (whole, name?: string, dec?: string, hex?: string) => {
      if (name) return ENTITIES[name.toLowerCase()];
      const code = dec ? parseInt(dec, 10) : parseInt(hex!, 16);
      return code > 0 && code <= 0x10ffff && !(code >= 0xd800 && code <= 0xdfff) ? String.fromCodePoint(code) : whole;
    })
    .trim();

/** Read a bookmarks file as Chrome, Edge and Firefox export it. Only web addresses are kept. */
export function parseBookmarks(html: string): Imported[] {
  const out: Imported[] = [];
  const stack: string[] = [];
  let pending = "";
  const tag = /<(\/?)(dl|h3|a)\b/gi;
  const ends: Record<string, RegExp | null> = { h3: /<\/h3\s*>/gi, a: /<\/a\s*>/gi };
  // One pass over the file, whatever is in it: an end that is missing once is not looked for again.
  for (let m = tag.exec(html); m; m = tag.exec(html)) {
    const name = m[2].toLowerCase();
    if (name === "dl") {
      if (m[1]) stack.pop();
      else stack.push(pending);
      pending = "";
      continue;
    }
    const open = html.indexOf(">", tag.lastIndex);
    const end = ends[name];
    if (open < 0) break;
    if (m[1] || !end) continue;
    end.lastIndex = open + 1;
    const close = end.exec(html);
    if (!close) {
      ends[name] = null;
      continue;
    }
    const attrs = html.slice(tag.lastIndex, open);
    const text = decode(html.slice(open + 1, close.index)).replace(/\s+/g, " ");
    tag.lastIndex = end.lastIndex;
    // the bookmarks bar's own folder counts as the top level
    if (name === "h3") pending = /personal_toolbar_folder="true"/i.test(attrs) ? "" : text;
    else {
      const url = decode(/\bhref="([^"]*)"/i.exec(attrs)?.[1] ?? "");
      // Chrome writes the icon into the file, so nothing has to be fetched
      const icon = /\bicon="(data:image\/[a-z.+-]+;base64,[a-z0-9+/=]{1,12000})"/i.exec(attrs)?.[1];
      if (!/^https?:\/\//i.test(url)) continue;
      const folder = stack.filter(Boolean).join(" / ");
      out.push({ url, title: text || url, ...(folder ? { folder } : {}), ...(icon ? { icon } : {}) });
    }
  }
  return out;
}

const escape = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

type Saved = { title: string; url: string; folder?: string; icon?: string };
interface Folder {
  links: Saved[];
  inside: Map<string, Folder>;
}
const emptyFolder = (): Folder => ({ links: [], inside: new Map() });

/** The HTML file every browser can import. "Work / Plans" is a folder in a folder, as it was when imported. */
export function exportBookmarks(list: Saved[]): string {
  const top = emptyFolder();
  for (const b of list) {
    let at = top;
    for (const name of (b.folder ?? "").split(" / ").filter(Boolean)) {
      if (!at.inside.has(name)) at.inside.set(name, emptyFolder());
      at = at.inside.get(name)!;
    }
    at.links.push(b);
  }
  const link = (b: Saved) => `<DT><A HREF="${escape(b.url)}"${b.icon?.startsWith("data:") ? ` ICON="${escape(b.icon)}"` : ""}>${escape(b.title)}</A>`;
  const write = (f: Folder): string[] => [...f.links.map(link), ...[...f.inside].flatMap(([name, x]) => [`<DT><H3>${escape(name)}</H3>`, "<DL><p>", ...write(x), "</DL><p>"])];
  return ["<!DOCTYPE NETSCAPE-Bookmark-file-1>", '<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">', "<TITLE>Bookmarks</TITLE>", "<H1>Bookmarks</H1>", "<DL><p>", ...write(top), "</DL><p>", ""].join("\n");
}
