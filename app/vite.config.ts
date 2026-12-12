import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { releaseNotes } from "./vite.changelog.ts";

// Fixed port: Tauri loads the interface from here during development.
export default defineConfig({
  plugins: [svelte(), releaseNotes()],
  clearScreen: false,
  // ../tools/upstream-seen.json (the ids other projects list) is bundled by lib/requestFilter.ts.
  server: { port: 1420, strictPort: true, fs: { allow: [".."] } },
  build: { target: "es2022", outDir: "dist" },
});
