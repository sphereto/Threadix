import { defineConfig } from "vite";
import preact from "@preact/preset-vite";
import { fileURLToPath } from "node:url";

const preview = (file: string) => fileURLToPath(new URL(`./src/preview/${file}`, import.meta.url));

export default defineConfig(({ mode }) => ({
  plugins: [preact()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  // `--mode preview` swaps the Tauri bridge for an in-browser mock (see scripts/build-preview.mjs).
  base: mode === "preview" ? "./" : "/",
  resolve: {
    alias:
      mode === "preview"
        ? { "@tauri-apps/api/core": preview("tauri-core.ts"), "@tauri-apps/api/event": preview("tauri-event.ts") }
        : {},
  },
  // WebView2 is evergreen Chromium, so modern output is safe and smaller.
  build: { target: "chrome110", outDir: "dist" },
}));
