import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import laravel from 'laravel-vite-plugin'

export default defineConfig({
  plugins: [laravel({ input: 'resources/js/app.ts', detectTls: false }), svelte()],
  server: { host: '127.0.0.1' },
})
