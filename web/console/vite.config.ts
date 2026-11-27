import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react-swc";
import { defineConfig } from "vite";

const rootDir = fileURLToPath(new URL(".", import.meta.url));
const DEV_SERVER_PORT = 5174;
const LOG_TERMINAL_BACKEND_URL = process.env.FACEPAY_CONSOLE_BACKEND_URL ?? "http://127.0.0.1:8086";

export default defineConfig({
  root: rootDir,
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": resolve(rootDir, "src"),
    },
  },
  build: {
    outDir: process.env.VITE_OUT_DIR
      ? resolve(rootDir, process.env.VITE_OUT_DIR)
      : resolve(rootDir, "dist"),
    emptyOutDir: true,
    target: "es2022",
    sourcemap: false,
    // The log-terminal CSP allows fonts only from 'self'; inlined data: fonts are blocked.
    assetsInlineLimit: 0,
  },
  server: {
    port: DEV_SERVER_PORT,
    proxy: {
      "/api": {
        target: LOG_TERMINAL_BACKEND_URL,
        changeOrigin: false,
        configure: (proxy) => {
          proxy.on("proxyRes", (proxyRes, _req, res) => {
            const contentType = String(proxyRes.headers["content-type"] ?? "");
            if (!contentType.startsWith("text/event-stream")) return;
            // Node holds response headers until the first body chunk; an idle SSE
            // stream would never fire EventSource.onopen behind the proxy.
            process.nextTick(() => res.flushHeaders());
          });
        },
      },
      "/ws": {
        target: LOG_TERMINAL_BACKEND_URL,
        ws: true,
        changeOrigin: false,
      },
    },
  },
});
