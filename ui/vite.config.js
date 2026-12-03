import { defineConfig } from "vite";

// Tauri mong frontend chạy ở cổng cố định khi dev.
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
