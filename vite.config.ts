import { defineConfig } from "vite";
import preact from "@preact/preset-vite";

export default defineConfig({
  plugins: [preact()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  // WebView2 is evergreen Chromium, so modern output is safe and smaller.
  build: { target: "chrome110", outDir: "dist" },
});
