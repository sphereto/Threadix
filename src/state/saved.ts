import type { Persisted } from "./store.ts";

type Read = (key: string) => Promise<string | null | undefined>;
type Write = (key: string, value: string) => Promise<unknown>;

/**
 * What was saved last time. `keep` is false when it is there but cannot be read: saving must then stay off, or an
 * empty start would replace it. Text that is damaged is put aside first, so it can still be rescued.
 */
export async function readSaved(read: Read, write: Write, wait = 300): Promise<{ saved: Partial<Persisted> | null; keep: boolean }> {
  let raw: string | null | undefined;
  for (let attempt = 0; ; attempt++) {
    try {
      raw = await read("app");
      break;
    } catch {
      if (attempt === 2) return { saved: null, keep: false };
      await new Promise((r) => setTimeout(r, wait));
    }
  }
  if (!raw) return { saved: null, keep: true };
  try {
    const saved: unknown = JSON.parse(raw);
    if (saved && typeof saved === "object" && !Array.isArray(saved)) return { saved: saved as Partial<Persisted>, keep: true };
  } catch {
    /* damaged: below */
  }
  try {
    await write("app-damaged", raw);
    return { saved: null, keep: true };
  } catch {
    return { saved: null, keep: false };
  }
}
