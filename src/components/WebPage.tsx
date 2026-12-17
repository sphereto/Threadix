import { call } from "../lib/tauri";
import { hostOf } from "../lib/url";
import { clearLoadError, useLoadError, type LoadError } from "../state/loaderror";
import { tabLabel } from "../state/native";
import type { Tab } from "../types";
import { NativeSlot } from "./NativeSlot";

const TEXT: Record<LoadError["kind"], [string, string]> = {
  certificate: ["Your connection isn't private", "The site's certificate is wrong or out of date, so it was not opened. Someone could be reading or changing what you send."],
  dns: ["Site not found", "Check the address for a typing mistake."],
  offline: ["You're offline", "Check your network connection."],
  connect: ["Can't reach this site", "The site may be down, or something is blocking the connection."],
  timeout: ["The site took too long", "It didn't answer in time."],
  response: ["The site sent a bad answer", "It may be set up wrongly."],
};

/** A tab's web page, or our error page in its place. */
export function WebPage({ tab }: { tab: Tab }) {
  const error = useLoadError((s) => s.errors[tab.id]);
  const label = tabLabel(tab.id);
  if (!error || error.url !== tab.url) return <NativeSlot key={tab.id} label={label} note={tab.url} />;
  const [title, text] = TEXT[error.kind];
  return (
    <div className="loaderr" role="alert">
      <h1>{title}</h1>
      <p>{hostOf(error.url)}</p>
      <p>{text}</p>
      <button
        className="btn"
        onClick={() => {
          clearLoadError(label);
          void call("view_reload", { label });
        }}
      >
        Try again
      </button>
    </div>
  );
}
