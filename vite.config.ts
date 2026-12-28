import { defineConfig } from 'vitest/config'
import vue from '@vitejs/plugin-vue'

export default defineConfig({
  plugins: [vue()],
  base: './',
  // dist/ is for Setup: Tauri packs this whole folder into the app.
  build: { outDir: 'build' },
  server: { port: 26518, strictPort: true, watch: { ignored: ['**/src-tauri/**', '**/.artifacts/**'] } },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
    css: { include: /shell\.css/ },
  },
})
