import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { resolve } from 'node:path';

// Lists every file the standalone player page loads, so the editor can pack
// exactly those into an exported project.
function playerManifest(): Plugin {
  return {
    name: 'grafix-player-manifest',
    apply: 'build',
    generateBundle(_options, bundle) {
      const files = new Set<string>(['player.html']);
      const visit = (fileName: string) => {
        const output = bundle[fileName];
        if (!output || files.has(fileName)) return;
        files.add(fileName);
        if (output.type !== 'chunk') return;
        output.imports.forEach(visit);
        output.dynamicImports.forEach(visit);
        output.viteMetadata?.importedAssets.forEach((asset) => files.add(asset));
        output.viteMetadata?.importedCss.forEach((css) => files.add(css));
      };
      for (const [fileName, output] of Object.entries(bundle)) {
        if (output.type === 'chunk' && output.isEntry && output.name === 'player') visit(fileName);
      }
      this.emitFile({
        type: 'asset',
        fileName: 'player-files.json',
        source: JSON.stringify([...files].sort(), null, 2),
      });
    },
  };
}

export default defineConfig({
  // Relative base so the static build runs from any path.
  base: './',
  plugins: [svelte(), playerManifest()],
  build: {
    target: 'es2022',
    // The engine is one large wasm module by design.
    chunkSizeWarningLimit: 4096,
    rollupOptions: {
      input: {
        main: resolve(import.meta.dirname, 'index.html'),
        player: resolve(import.meta.dirname, 'player.html'),
      },
    },
  },
  server: { port: 5173, strictPort: true },
});
