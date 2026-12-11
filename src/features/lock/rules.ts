/**
 * What counts as a valid PIN or passphrase. Mirrors `crates/security/src/secret.rs` (`classify`),
 * which is the real check; this only lets the form say what is wrong before anything is sent.
 * Keep this file to plain TypeScript with no imports, so `rules.test.mjs` can load it with Node.
 */
export type SecretKind = "pin" | "passphrase";

export const PIN_LEN = 6;
export const MIN_PASSPHRASE = 12;

/** Spaces count. Nothing is trimmed, here or in Rust. */
export function classify(secret: string): SecretKind | null {
  if (secret.length === PIN_LEN && /^[0-9]+$/.test(secret)) return "pin";
  return [...secret].length >= MIN_PASSPHRASE ? "passphrase" : null;
}

export const RULE_TEXT = `A ${PIN_LEN}-digit PIN, or a passphrase of at least ${MIN_PASSPHRASE} characters.`;

/** `null` when the secret is acceptable. */
export function problem(secret: string): string | null {
  return classify(secret) ? null : `Use ${RULE_TEXT.charAt(0).toLowerCase()}${RULE_TEXT.slice(1)}`;
}

/** 90 -> "1:30", 5 -> "0:05". */
export function clock(secs: number): string {
  const s = Math.max(0, Math.ceil(secs));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
