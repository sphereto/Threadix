import { toast } from "../features/panes/toast";

/** Copies, and says whether it worked. */
export async function copyText(text: string, done: string) {
  try {
    await navigator.clipboard.writeText(text);
    toast(done, 2500);
  } catch {
    toast("Could not copy. Click in the Threadix window and try again.");
  }
}
