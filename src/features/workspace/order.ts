// Pure helper for drag-to-reorder. Matches `settings::move_session` in crates/storage.

/** A copy of `list` with the item at `from` moved so it ends up at index `to` (clamped). */
export function moveItem<T>(list: readonly T[], from: number, to: number): T[] {
  if (from < 0 || from >= list.length || list.length === 0) return [...list];
  const target = Math.min(Math.max(to, 0), list.length - 1);
  const next = [...list];
  const [item] = next.splice(from, 1);
  next.splice(target, 0, item as T);
  return next;
}
