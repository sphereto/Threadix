export interface Imported {
  url: string;
  title: string;
  folder?: string;
  icon?: string;
}

const ENTITIES: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'" };
const decode = (s: string) => s.replace(/&(amp|lt|gt|quot|#39);/g, (_, e: string) => ENTITIES[e]).trim();

/** Read a bookmarks file as Chrome, Edge and Firefox export it. Only web addresses are kept. */
export function parseBookmarks(html: string): Imported[] {
  const out: Imported[] = [];
  const stack: string[] = [];
  let pending = "";
  const token = /<h3([^>]*)>(.*?)<\/h3>|<(\/?)dl\b|<a\s([^>]*)>(.*?)<\/a>/gi;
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
