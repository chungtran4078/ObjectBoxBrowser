import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    // Only for development in a browser, see crates/obx-app/examples/dev_server.rs.
    proxy: { "/api": "http://127.0.0.1:1421" },
    watch: { ignored: ["**/src-tauri/**", "**/target/**", "**/crates/**"] },
  },
  build: { target: ["safari16", "chrome111"] },
});
