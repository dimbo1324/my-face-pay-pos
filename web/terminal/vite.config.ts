import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react-swc";
import { defineConfig } from "vite";

const rootDir = fileURLToPath(new URL(".", import.meta.url));
const DEV_SERVER_PORT = 5174;
const LOG_TERMINAL_BACKEND_URL = "http://127.0.0.1:8086";

export default defineConfig({
  root: rootDir,
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": resolve(rootDir, "src"),
    },
  },
  build: {
    // Outputs to local `dist/` while the placeholder UI is in place.
    // Once the React terminal replaces the legacy bundle, switch `outDir` to
    // `../../services/log-terminal/src/ui/dist`.
    outDir: resolve(rootDir, "dist"),
    emptyOutDir: true,
    target: "es2022",
    sourcemap: false,
  },
  server: {
    port: DEV_SERVER_PORT,
    proxy: {
      "/api": {
        target: LOG_TERMINAL_BACKEND_URL,
        changeOrigin: false,
      },
    },
  },
});
