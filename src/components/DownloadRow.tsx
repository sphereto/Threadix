import { toast } from "../features/panes/toast";
import { ago, bytes, eta, fileBadge } from "../lib/format";
import { call } from "../lib/tauri";
import type { Download } from "../types";
import { Icon } from "./Icon";

export function downloadMeta(d: Download, compact: boolean): { text: string; error: boolean } {
  if (d.state === "progress") {
    const parts = [d.total ? `${bytes(d.bytes)} of ${bytes(d.total)}` : `${bytes(d.bytes)} downloaded`];
    if (d.paused) parts.push("Paused");
    if (d.speed > 1024) parts.push(`${bytes(d.speed)}/s`);
    if (d.total && d.speed > 0) parts.push(eta((d.total - d.bytes) / d.speed));
    return { text: parts.join(" · "), error: false };
  }
  if (d.state === "failed") return { text: `Failed · ${(d.error ?? "network interrupted").replace(/^Failed · /, "")}`, error: true };
  const parts = [bytes(d.bytes)];
  if (!compact && d.host) parts.push(d.host);
  parts.push(ago(d.finished ?? d.started));
  return { text: parts.join(" · "), error: false };
}

/** One download, as in the mockup: type badge, name + meta line, progress bar, actions. */
export function DownloadRow({
  d,
  compact = false,
  missing = !!d.missing,
  onReveal,
  onRetry,
  onOpen,
  more,
}: {
  d: Download;
  compact?: boolean;
  missing?: boolean;
  onReveal: () => void;
  onRetry: () => void;
  onOpen?: () => void;
  more?: React.ReactNode;
}) {
  const { text, error } = downloadMeta(d, compact);
  const inProgress = d.state === "progress";
  const control = (action: "pause" | "resume" | "cancel") =>
    void call("download_control", { id: d.id, action }).catch((e) => toast(String(e)));
  const pct = d.total ? Math.min(100, (d.bytes / d.total) * 100) : null;
  return (
    <div className={`dr${missing ? " gone" : ""}`}>
      <div className="fi" aria-hidden="true">{fileBadge(d.name)}</div>
      <div className="m">
        <b title={d.name} onDoubleClick={onOpen} style={onOpen && d.state === "done" ? { cursor: "pointer" } : undefined}>{d.name}</b>
        <small className={error ? "er" : ""}>{missing ? "File moved or deleted" : text}</small>
        {inProgress && (
          <div className={`pb2${pct === null ? " ind" : ""}`} role="progressbar" aria-valuenow={pct ?? undefined} aria-valuemin={0} aria-valuemax={100} aria-label={`Downloading ${d.name}`}>
            <i style={pct === null ? undefined : { width: `${pct}%` }} />
          </div>
        )}
      </div>
      {inProgress && (
        <>
          <button className="ib" title={d.paused ? "Resume" : "Pause"} aria-label={d.paused ? "Resume download" : "Pause download"} onClick={() => control(d.paused ? "resume" : "pause")}>
            <Icon name={d.paused ? "download" : "pause"} />
          </button>
          <button className="ib" title="Cancel" aria-label="Cancel download" onClick={() => control("cancel")}>
            <Icon name="close" />
          </button>
        </>
      )}
      {d.state === "done" && !missing && (
        <button className="ib" title="Show in folder" aria-label="Show in folder" onClick={onReveal}>
          <Icon name="folder" />
        </button>
      )}
      {(d.state === "failed" || missing) && (
        <button className="ib" title="Retry" aria-label="Retry download" onClick={onRetry}>
          <Icon name="reload" />
        </button>
      )}
      {more}
    </div>
  );
}
