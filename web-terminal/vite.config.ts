import { defineConfig } from "vite";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL(".", import.meta.url));
const rustUiOutDir = resolve(root, "../services/log-terminal/src/ui/dist");

export default defineConfig({
  root,
  base: "./",
  publicDir: false,
  build: {
    outDir: rustUiOutDir,
    emptyOutDir: true,
    assetsDir: "assets",
    target: "es2022",
    cssMinify: true,
    sourcemap: false,
    rollupOptions: {
      output: {
        entryFileNames: "assets/app.js",
        chunkFileNames: "assets/[name].js",
        assetFileNames: (assetInfo) => {
          const names = assetInfo.names ?? [];
          if (names.some((name) => name.endsWith(".css"))) {
            return "assets/app.css";
          }
          return "assets/[name][extname]";
        },
      },
    },
  },
  server: {
    port: 5174,
    proxy: {
      "/api": {
        target: "http://127.0.0.1:8086",
        changeOrigin: false,
      },
    },
  },
});
