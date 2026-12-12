import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'

export default defineConfig({
  publicDir: fileURLToPath(new URL('./public', import.meta.url)),
  plugins: [svelte()],
  build: { outDir: '../dist/controller', emptyOutDir: true },
})
