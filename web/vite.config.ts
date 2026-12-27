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
  },
})
