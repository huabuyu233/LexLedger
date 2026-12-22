import { defineConfig } from 'vite'
import { readFileSync } from 'node:fs'
import { viteSingleFile } from 'vite-plugin-singlefile'
import tailwindcss from '@tailwindcss/vite'
export default defineConfig({
  plugins: [
    {
      name: 'embedded-lexicons',
      enforce: 'pre',
      load(id) {
        if (!id.endsWith('.tsv.gz?inline')) return
        const encoded = readFileSync(id.split('?')[0]).toString('base64')
        return 'export default "data:application/gzip;base64,' + encoded + '"'
      },
    },
    tailwindcss(),
    viteSingleFile(),
  ],
  build: { target: 'es2022', reportCompressedSize: false },
})
