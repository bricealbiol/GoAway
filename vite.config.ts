import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";
import { version } from "./package.json";

export default defineConfig({
  root: "ui",
  plugins: [svelte()],
  define: { __VERSION__: JSON.stringify(version) },
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] } },
  // WebView2 suit les versions de Chromium.
  build: { outDir: "../dist", emptyOutDir: true, target: "chrome111" },
  test: { include: ["src/**/*.test.ts"] },
});
