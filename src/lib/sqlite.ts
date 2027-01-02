// Just enough of the SQLite file format to read one table: used to import another browser's
// history. Read only, UTF-8 databases, rowid tables. https://sqlite.org/fileformat.html

export type Value = number | string | Uint8Array | null;
export interface Table {
  columns: string[];
  rows: Value[][];
}

const text = new TextDecoder();
const DAMAGED = "The history file is damaged.";

/** A big-endian variable-length integer: [value, bytes used]. */
function varint(b: Uint8Array, at: number): [number, number] {
  let v = 0;
  for (let i = 0; i < 8; i++) {
    const byte = b[at + i];
    v = v * 128 + (byte & 0x7f);
    if (!(byte & 0x80)) return [v, i + 1];
  }
  return [v * 256 + b[at + 8], 9];
}

/** Signed big-endian integer. Past 2^53 the last digits are rounded, which timestamps can bear. */
function int(b: Uint8Array, at: number, size: number): number {
  let v = b[at] & 0x80 ? -1n : 0n;
  for (let i = 0; i < size; i++) v = (v << 8n) | BigInt(b[at + i]);
  return Number(v);
}

function record(p: Uint8Array): Value[] {
  const [header, used] = varint(p, 0);
  if (!(header <= p.length)) throw new Error(DAMAGED);
  const out: Value[] = [];
  let at = used;
  let body = header;
  while (at < header) {
    const [type, n] = varint(p, at);
    at += n;
    let size = 0;
    if (type && !(body <= p.length)) throw new Error(DAMAGED);
    if (type === 0) out.push(null);
    else if (type <= 6) {
      size = [1, 2, 3, 4, 6, 8][type - 1];
      if (body + size > p.length) throw new Error(DAMAGED);
      out.push(int(p, body, size));
    } else if (type === 7) {
      size = 8;
      if (body + size > p.length) throw new Error(DAMAGED);
      out.push(new DataView(p.buffer, p.byteOffset + body, 8).getFloat64(0));
    } else if (type === 8 || type === 9) out.push(type - 8);
    else {
      size = (type - 12 - (type % 2)) / 2;
      const bytes = p.subarray(body, body + size);
      out.push(type % 2 ? text.decode(bytes) : bytes);
    }
    body += size;
  }
  return out;
}

class Database {
  private b: Uint8Array;
  private view: DataView;
  private page: number;
  private usable: number;

  constructor(b: Uint8Array) {
    this.b = b;
    if (b.length < 100 || text.decode(b.subarray(0, 15)) !== "SQLite format 3") throw new Error("Not a browser history file.");
    this.view = new DataView(b.buffer, b.byteOffset, b.byteLength);
    const size = this.view.getUint16(16);
    this.page = size === 1 ? 65536 : size;
    this.usable = this.page - b[20];
    if (this.view.getUint32(56) > 1) throw new Error("This history file uses an unsupported text encoding.");
  }

  /** Calls `row` for every row of the table whose tree starts at page `root`. */
  walk(root: number, row: (rowid: number, values: Value[]) => void, depth = 0, seen = new Set<number>()) {
    const start = (root - 1) * this.page;
    const head = start + (root === 1 ? 100 : 0);
    if (depth > 40 || start < 0 || start + this.page > this.b.length) throw new Error(DAMAGED);
    if (seen.has(root)) throw new Error(DAMAGED); // a page that leads back to itself would never end
    seen.add(root);
    const kind = this.b[head];
    const cells = this.view.getUint16(head + 3);
    if (kind === 5) {
      for (let i = 0; i < cells; i++) this.walk(this.view.getUint32(start + this.view.getUint16(head + 12 + i * 2)), row, depth + 1, seen);
      this.walk(this.view.getUint32(head + 8), row, depth + 1, seen);
    } else if (kind === 13) {
      for (let i = 0; i < cells; i++) {
        let at = start + this.view.getUint16(head + 8 + i * 2);
        const [size, a] = varint(this.b, at);
        at += a;
        const [rowid, c] = varint(this.b, at);
        row(rowid, record(this.payload(at + c, size)));
      }
    } else throw new Error(DAMAGED);
  }

  /** A row's bytes, gathered from its overflow pages when it does not fit in one. */
  private payload(at: number, size: number): Uint8Array {
    const max = this.usable - 35;
    if (size <= max) return this.b.subarray(at, at + size);
    if (size > this.b.length) throw new Error(DAMAGED);
    const min = Math.floor(((this.usable - 12) * 32) / 255) - 23;
    const k = min + ((size - min) % (this.usable - 4));
    let have = k <= max ? k : min;
    const out = new Uint8Array(size);
    out.set(this.b.subarray(at, at + have));
    let next = this.view.getUint32(at + have);
    while (next && have < size) {
      const start = (next - 1) * this.page;
      const take = Math.min(size - have, this.usable - 4);
      out.set(this.b.subarray(start + 4, start + 4 + take), have);
      have += take;
      next = this.view.getUint32(start);
    }
    return out;
  }
}

/** Every row of `name`. A column declared `INTEGER PRIMARY KEY` holds the row number. */
export function readTable(file: Uint8Array, name: string): Table {
  const db = new Database(file);
  let root = 0;
  let sql = "";
  db.walk(1, (_, [type, , table, page, create]) => {
    if (type === "table" && table === name) {
      root = page as number;
      sql = String(create);
    }
  });
  if (!root) throw new Error("No browsing history in that file.");
  const parts = sql.slice(sql.indexOf("(") + 1, sql.lastIndexOf(")")).split(/,(?![^(]*\))/);
  const columns = parts.map((p) => p.trim().split(/\s+/)[0].replace(/["`[\]]/g, ""));
  const key = parts.findIndex((p) => /integer\s+primary\s+key/i.test(p));
  const rows: Value[][] = [];
  db.walk(root, (rowid, values) => {
    if (key >= 0) values[key] = rowid;
    rows.push(values);
  });
  return { columns, rows };
}
