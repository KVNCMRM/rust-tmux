import { defineConfig } from "vite";

// Tauri expects the dev server on a fixed port and the build in ../dist.
export default defineConfig({
  root: "ui",
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    outDir: "../dist",
    emptyOutDir: true,
  },
});
