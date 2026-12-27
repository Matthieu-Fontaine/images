import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [svelte()],
  build: {
    // Inlined assets become data: URLs, which the server's content policy blocks.
    assetsInlineLimit: 0,
  },
})
