/**
 * Tabs are opened one after the other. Two at once each looked for "the tab that is new" in the same list, so a
 * quick second Ctrl+T could end up moving or focusing the first one. Held-key repeats are not queued (they are
 * simply skipped while a tab is being made), so letting go of the key stops the tabs at once.
 */
let tail: Promise<unknown> = Promise.resolve();
let waiting = 0;

export function inTurn<T>(job: () => Promise<T>): Promise<T> {
  waiting++;
  const result = tail.then(job);
  tail = result.then(
    () => undefined,
    () => undefined,
  );
  return result.finally(() => {
    waiting--;
  });
}

/** True while a tab is being made or waits its turn. */
export const tabsBusy = () => waiting > 0;
