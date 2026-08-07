import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import path from "path";
import { fileURLToPath } from "url";

// ESM-safe __dirname (package.json has "type":"module")
const __filename = fileURLToPath(import.meta.url);
const __dirname  = path.dirname(__filename);

// Resolved path to the `buffer` npm package index — used to fix plotly's
// `require('buffer/')` which esbuild can't resolve without an explicit alias.
const bufferPath = path.resolve(__dirname, "node_modules/buffer/index.js");

/**
 * AK-TERMINAL — Vite Configuration
 *
 * FIX: react-plotly.js is a CommonJS module. If excluded from optimizeDeps,
 * Vite serves the raw CJS file in dev mode without ESM interop, causing:
 * "does not provide an export named 'default'"
 *
 * Solution: include it in optimizeDeps so Vite pre-bundles it (CJS→ESM).
 * This does NOT affect lazy-loading — React.lazy still splits chunks correctly.
 * The manualChunks config handles production build splitting independently.
 */
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  envPrefix: ["VITE_", "TAURI_"],

  // ── Node.js polyfills for CJS packages bundled into the browser ──────────
  // plotly.js and its deps reference `global` expecting Node's globalThis.
  define: {
    global: "globalThis",
  },

  resolve: {
    alias: [
      // Redirect `buffer/` (CJS idiom: trailing slash forces npm pkg over
      // Node built-in) to the installed `buffer` polyfill package.
      // This regex must match the exact string — not prefix-match `buffer/...`.
      { find: /^buffer\/$/, replacement: bufferPath },
    ],
  },

  optimizeDeps: {
    esbuildOptions: {
      // Same `global` polyfill for esbuild's dep-optimizer pass (runs
      // independently of Vite's plugin pipeline, so needs its own define).
      define: { global: "globalThis" },
      plugins: [
        {
          // esbuild plugin: intercept `buffer/` during pre-bundling so
          // plotly.js's image-trace helper resolves cleanly.
          name: "resolve-buffer-slash",
          setup(build) {
            build.onResolve({ filter: /^buffer\/$/ }, () => ({
              path: bufferPath,
            }));
          },
        },
      ],
    },
    include: [
      "react",
      "react-dom",
      "zustand",
      "lightweight-charts",
      "@tauri-apps/api",
      "@tauri-apps/api/event",
      // CRITICAL FIX: CJS modules must be pre-bundled for ESM interop to work.
      // Excluding them causes "does not provide an export named 'default'" in dev.
      "react-plotly.js",
      "plotly.js",
    ],
  },

  build: {
    target: "es2021",
    minify: !process.env.TAURI_DEBUG ? "esbuild" : false,
    sourcemap: !!process.env.TAURI_DEBUG,
    chunkSizeWarningLimit: 2000,
    rollupOptions: {
      output: {
        manualChunks: {
          // Production build chunks — isolate heavy deps by feature
          "vendor-plotly":    ["react-plotly.js", "plotly.js"],
          "vendor-lwcharts":  ["lightweight-charts"],
          "vendor-three":     ["three"],
          "vendor-react":     ["react", "react-dom"],
          "vendor-tauri":     ["@tauri-apps/api", "@tauri-apps/plugin-shell"],
          "vendor-state":     ["zustand"],
        },
      },
    },
  },
});
