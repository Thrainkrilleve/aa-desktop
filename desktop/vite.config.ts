import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    watch: {
      // Cargo builds inside desktop/. Watching target/ makes Vite crash on
      // Windows (EBUSY) while the .exe is being written; Tauri watches the
      // Rust sources itself.
      ignored: ["**/target/**", "**/src-tauri/**", "**/core/**"],
    },
  },
  build: {
    target: "es2022",
    cssCodeSplit: false,
    assetsInlineLimit: 0,
    modulePreload: false,
  },
});
