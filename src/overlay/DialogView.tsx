import { useState, type FormEvent } from "react";
import { sendAction } from "../state/overlay";
import type { PageDialog } from "../state/pagedialog";

const host = (url: string) => {
  try {
    const u = new URL(url);
    if (!u.host) return "This page";
    return u.protocol === "http:" ? `${u.host} (not secure)` : u.host;
  } catch {
    return "This page";
  }
};

export function DialogView({ d }: { d: PageDialog }) {
  const [text, setText] = useState(d.value);
  const [secret, setSecret] = useState("");
  const answer = (ok: boolean) => sendAction("dialog", "dialog.answer", { id: d.id, ok, text, secret });
  const submit = (e: FormEvent) => (e.preventDefault(), answer(true));
  const title =
    d.kind === "external" ? (d.from ? `${d.from} wants to open another app` : "Open another app?") : d.kind === "leave" ? "Leave this page?" : d.kind === "auth" ? `Sign in to ${host(d.origin)}` : `${host(d.origin)} says`;
  return (
    <form className="pp dlg" onSubmit={submit}>
      <strong>{title}</strong>
      <p>{d.kind === "leave" ? "Changes you made may not be saved." : d.message}</p>
      {(d.kind === "prompt" || d.kind === "auth") && <input autoFocus aria-label={d.kind === "auth" ? "User name" : title} placeholder={d.kind === "auth" ? "User name" : ""} value={text} onChange={(e) => setText(e.target.value)} />}
      {d.kind === "auth" && <input type="password" aria-label="Password" placeholder="Password" value={secret} onChange={(e) => setSecret(e.target.value)} />}
      <div>
        {d.kind !== "alert" && (
          <button type="button" className="btn" autoFocus={d.kind === "external" || d.kind === "leave"} onClick={() => answer(false)}>
            Cancel
          </button>
        )}
        <button type="submit" className="btn" autoFocus={d.kind === "alert" || d.kind === "confirm"}>
          {d.kind === "external" ? "Open" : d.kind === "leave" ? "Leave" : d.kind === "auth" ? "Sign in" : "OK"}
        </button>
      </div>
    </form>
  );
}
