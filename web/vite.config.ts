import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [svelte()],
  server: {
    // `npm run dev` serves the page; the Rust application answers the rest.
    proxy: { '/api': 'http://127.0.0.1:8420' },
  },
  build: {
    // Inlined assets become data: URLs, which the server's content policy blocks.
    assetsInlineLimit: 0,
    // MapLibre weighs 1 MB; it comes from this machine, and only for the map.
    chunkSizeWarningLimit: 1100,
    // Libraries may be distributed on condition that their licence follows.
    license: { fileName: 'licences.md' },
  },
})
