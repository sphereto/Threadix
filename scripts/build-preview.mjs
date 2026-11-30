// Builds a single self-contained HTML file of the UI running against a mock backend.
// Output: dist-preview/threadix-preview.html (no network, no Tauri needed). Run: npm run preview:build
import { execFileSync } from "node:child_process";
import { readFileSync, rmSync, writeFileSync, statSync } from "node:fs";
import path from "node:path";

const out = "dist-preview";
rmSync(out, { recursive: true, force: true });
const win = process.platform === "win32";
execFileSync(win ? "npx.cmd" : "npx", ["vite", "build", "--mode", "preview", "--outDir", out, "--emptyOutDir"], {
  stdio: "inherit",
  shell: win,
});

const read = (f) => readFileSync(path.join(out, f), "utf8");
let html = read("index.html");
html = html
  .replace(/<link rel="stylesheet"[^>]*href="\.\/([^"]+)"[^>]*>/g, (_, f) => `<style>${read(f)}</style>`)
  .replace(
    /<script type="module"[^>]*src="\.\/([^"]+)"[^>]*><\/script>/g,
    (_, f) => `<script type="module">${read(f).replace(/<\/script/gi, "<\\/script")}</script>`,
  )
  .replace(/<meta name="viewport"[^>]*>/, '<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover" />')
  .replace("</head>", "<style>:root{box-sizing:border-box;padding-top:env(safe-area-inset-top,0px);padding-bottom:env(safe-area-inset-bottom,0px)}</style></head>")
  .replace("<title>Threadix</title>", "<title>Threadix UI preview</title>");

if (/(?:src|href)="\.\/assets/.test(html)) throw new Error("Preview still references external assets");
const file = path.join(out, "threadix-preview.html");
writeFileSync(file, html);
console.log(`Wrote ${file} (${Math.round(statSync(file).size / 1024)} KB)`);
