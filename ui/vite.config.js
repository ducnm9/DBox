import { defineConfig } from "vite";

// Tauri expects the frontend on a fixed port in dev.
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    outDir: "dist",
    target: "safari15",
    emptyOutDir: true,
  },
});
