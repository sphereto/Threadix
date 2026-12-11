/**
 * Runs workspace commands one at a time, in the order the person caused them, and applies the result.
 *
 * Every workspace command returns the whole workspace. If two are in flight, the first answer is already out
 * of date when it arrives, and applying it would make the screen jump back for a moment. So only the answer
 * to the last command in the queue is applied. If a command fails, the interface re-reads the workspace once
 * the queue is empty, so it never keeps showing a change the backend refused.
 */
export interface Runner<W> {
  run(cmd: string, args?: Record<string, unknown>): Promise<W>;
  /** true when nothing is queued or running */
  idle(): boolean;
}

export function createRunner<W>(call: (cmd: string, args?: Record<string, unknown>) => Promise<W>, apply: (w: W) => void): Runner<W> {
  let pending = 0;
  let chain: Promise<unknown> = Promise.resolve();
  const noop = () => {};

  async function run(cmd: string, args?: Record<string, unknown>): Promise<W> {
    pending += 1;
    const mine = chain.then(() => call(cmd, args));
    chain = mine.then(noop, noop);
    try {
      const w = await mine;
      if (pending === 1) apply(w);
      return w;
    } catch (e) {
      if (pending === 1) {
        try {
          const fresh = await call("ws_get");
          if (pending === 1) apply(fresh);
        } catch {
          /* keep what is on screen; the next command re-syncs */
        }
      }
      throw e;
    } finally {
      pending -= 1;
    }
  }
  return { run, idle: () => pending === 0 };
}
