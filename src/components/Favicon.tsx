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
  letter,
  className = "",
}: {
  src?: string | null;
  color?: string;
  accent?: boolean;
  size?: number;
  /** no icon known: show this text's first letter on a tint taken from the text, so rows are tellable apart without fetching anything */
  letter?: string;
  className?: string;
}) {
  const [bad, setBad] = useState(() => !!src && failed.has(src));
  const style: React.CSSProperties = {};
  if (color && !accent) style.background = color;
  if (accent) style.background = "var(--ac)";
  const mono = !src && !color && !accent && letter?.trim() ? letter.trim()[0].toUpperCase() : null;
  if (mono) {
    const hue = [...letter!].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7);
    style.background = `color-mix(in srgb, hsl(${hue} 70% 62%) 24%, var(--s3))`;
    style.color = `hsl(${hue} 75% 80%)`;
  }
  if (size) {
    style.width = size;
    style.height = size;
  }
  return (
    <i className={`fv${mono ? " l" : ""} ${className}`} style={style} aria-hidden="true">
      {mono}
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
