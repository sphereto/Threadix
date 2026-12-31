import type { ReactNode } from "react";

/** The top of every page of ours: its name on the left, what you can do to all of it on the right. */
export function PageHead({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="head">
      <h1 className="h1">{title}</h1>
      {children && <div className="head-a">{children}</div>}
    </div>
  );
}

/**
 * One line of any list: history, downloads, closed tabs. A 32px mark, a name over a short line, then time and buttons.
 * `onOpen` makes the middle a button.
 */
export function ListRow({ mark, title, meta, tip, bad, gone, aside, below, onOpen, className = "", children }: {
  mark: ReactNode;
  title: string;
  meta: string;
  tip?: string;
  /** the short line reports a failure */
  bad?: boolean;
  gone?: boolean;
  aside?: string;
  below?: ReactNode;
  onOpen?(): void;
  className?: string;
  children?: ReactNode;
}) {
  const middle = (
    <>
      <b>{title}</b>
      <small className={bad ? "er" : undefined}>{meta}</small>
      {below}
    </>
  );
  return (
    <div className={`li ${className}${gone ? " gone" : ""}`}>
      <div className="li-i">{mark}</div>
      {onOpen ? <button type="button" className="li-m" title={tip} onClick={onOpen}>{middle}</button> : <div className="li-m" title={tip}>{middle}</div>}
      {aside && <time>{aside}</time>}
      {children && <div className="li-a">{children}</div>}
    </div>
  );
}
