import { fileURLToPath } from 'node:url'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

const source = (path: string) => fileURLToPath(new URL('./src/' + path, import.meta.url))

export default defineConfig({
  envDir: false,
  publicDir: false,
  plugins: [react()],
  resolve: {
    alias: {
      '@/shared/ipc/gateway': source('app/viewer-media.ts'),
      '@': source(''),
    },
  },
  define: { 'process.env.NODE_ENV': JSON.stringify('production') },
  build: {
    outDir: 'dist-viewer',
    lib: {
      entry: source('app/viewer.tsx'),
      name: 'GalleryViewer',
      formats: ['iife'],
      fileName: () => 'viewer.js',
    },
  },
})
