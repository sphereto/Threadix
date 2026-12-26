// Minimal types for the unit tests, which run with Node's built-in runner (no @types/node, no test dependency):
//   node --experimental-strip-types --test src/features/panes/*.test.ts src/state/*.test.ts
declare module "node:test" {
  export function test(name: string, fn: () => void | Promise<void>): void;
}
declare module "node:assert/strict" {
  interface Assert {
    (value: unknown, message?: string): void;
    equal(actual: unknown, expected: unknown, message?: string): void;
    deepEqual(actual: unknown, expected: unknown, message?: string): void;
    ok(value: unknown, message?: string): void;
    rejects(p: Promise<unknown>, expected?: RegExp | object): Promise<void>;
    throws(fn: () => unknown, expected?: RegExp | object): void;
  }
  const assert: Assert;
  export default assert;
}
// the history import test builds a real database to read
declare module "node:fs" {
  export function mkdtempSync(prefix: string): string;
  export function readFileSync(path: string): ArrayBuffer;
}
declare module "node:os" {
  export function tmpdir(): string;
}
declare module "node:path" {
  export function join(...parts: string[]): string;
}
declare module "node:sqlite" {
  export class DatabaseSync {
    constructor(path: string);
    exec(sql: string): void;
    prepare(sql: string): { run(...values: unknown[]): void };
    close(): void;
  }
}
