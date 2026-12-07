import { useState } from "react";

const failed = new Set<string>();

/**
 * Small rounded square (as in the mockups). Shows the page's real favicon when the
 * page has reported one, otherwise a flat colour block. We never fetch icons for
 * sites you haven't opened — history/suggestions use plain squares.
 */
export function Favicon({
  src,
  color,
  accent,
  size,
  className = "",
}: {
  src?: string | null;
  color?: string;
  accent?: boolean;
  size?: number;
  className?: string;
}) {
  const [bad, setBad] = useState(() => !!src && failed.has(src));
  const style: React.CSSProperties = {};
  if (color && !accent) style.background = color;
  if (accent) style.background = "var(--ac)";
  if (size) {
    style.width = size;
    style.height = size;
  }
  return (
    <i className={`fv ${className}`} style={style} aria-hidden="true">
      {src && !bad && (
        <img
          src={src}
          alt=""
          draggable={false}
          referrerPolicy="no-referrer"
          onError={() => {
            failed.add(src);
            setBad(true);
          }}
        />
      )}
    </i>
  );
}
