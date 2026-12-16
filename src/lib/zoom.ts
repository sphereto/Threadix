const STEPS = [0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];

/** The next step up (1) or down (-1) from `from`, staying inside the list. */
export function nextZoom(from: number, dir: 1 | -1): number {
  const found = dir > 0 ? STEPS.find((z) => z > from + 0.001) : [...STEPS].reverse().find((z) => z < from - 0.001);
  return found ?? from;
}
