/**
 * ZeroTrace — Vite config
 * - Vue plugin
 * - Alias @ → src
 * - Friendly TS/Workers defaults
 */

import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
import path from 'node:path';

export default defineConfig({
  plugins: [vue()],
  server: {
    host: "127.0.0.1",
    port: 1430,
    strictPort: true,
    hmr: {
      protocol: 'ws',
      host: '127.0.0.1',
      port: 1430,
    },
    headers: {
      'Cache-Control': 'no-store',
    },
  },
  resolve: {
    alias: { '@': path.resolve(__dirname, 'src'), },
  },
  css: {
    preprocessorOptions: {
      scss: { additionalData: `@use "@/styles/overrides.scss" as *;`, },
    },
  },
  build: {
    sourcemap: true,
    target: 'es2022',
    rollupOptions: {
      output: {
        manualChunks: (id) => {
          if (id.includes('node_modules')) return 'vendor';
        },
      },
    },
  },
});
