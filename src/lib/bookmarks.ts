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
  const token = /<h3([^>]*)>(.*?)<\/h3>|<(\/?)dl\b|<a\s([^>]*)>(.*?)<\/a>/gis;
  for (const [, attrs, heading, closing, link, title] of html.matchAll(token)) {
    // the bookmarks bar's own folder counts as the top level
    if (heading !== undefined) pending = /personal_toolbar_folder="true"/i.test(attrs) ? "" : decode(heading);
    else if (closing !== undefined) {
      if (closing) stack.pop();
      else stack.push(pending);
      pending = "";
    } else {
      const url = decode(/\bhref="([^"]*)"/i.exec(link)?.[1] ?? "");
      // Chrome writes the icon into the file, so nothing has to be fetched
      const icon = /\bicon="(data:image\/[a-z.+-]+;base64,[a-z0-9+/=]{1,12000})"/i.exec(link)?.[1];
      if (!/^https?:\/\//i.test(url)) continue;
      const folder = stack.filter(Boolean).join(" / ");
      out.push({ url, title: decode(title) || url, ...(folder ? { folder } : {}), ...(icon ? { icon } : {}) });
    }
  }
  return out;
}

const escape = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** The HTML file every browser can import. */
export function exportBookmarks(list: { title: string; url: string; folder?: string; icon?: string }[]): string {
  const link = (b: (typeof list)[number]) => `<DT><A HREF="${escape(b.url)}"${b.icon?.startsWith("data:") ? ` ICON="${escape(b.icon)}"` : ""}>${escape(b.title)}</A>`;
  const folders = [...new Set(list.flatMap((b) => (b.folder ? [b.folder] : [])))];
  const body = [
    ...list.filter((b) => !b.folder).map(link),
    ...folders.flatMap((f) => [`<DT><H3>${escape(f)}</H3>`, "<DL><p>", ...list.filter((b) => b.folder === f).map(link), "</DL><p>"]),
  ];
  return ["<!DOCTYPE NETSCAPE-Bookmark-file-1>", '<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">', "<TITLE>Bookmarks</TITLE>", "<H1>Bookmarks</H1>", "<DL><p>", ...body, "</DL><p>", ""].join("\n");
}
