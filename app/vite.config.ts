import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri loads the dev server on a fixed port (see src-tauri/tauri.conf.json).
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "es2022",
    outDir: "dist",
    // WebView2 (Chromium) supports module preload natively, so Vite's
    // polyfill is not needed; leaving it out also keeps Vite's own code
    // out of the bundle and its notice out of THIRD-PARTY-NOTICES.txt.
    modulePreload: { polyfill: false },
    // One bundle, loaded from disk once when the app starts; the notes
    // editor (CodeMirror) takes it past Vite's 500 kB web-download warning.
    chunkSizeWarningLimit: 800,
  },
});
