import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    // The development server (crates/dev-server) provides the core in a browser.
    proxy: { "/api": "http://127.0.0.1:4820" },
  },
  build: { target: "es2022", chunkSizeWarningLimit: 900 },
});
