// Files bundled for the examples that need a model, a picture or a video.
// Opening such an example puts its files in this browser's library, exactly
// as importing them would, so the project saves, reloads and exports like
// any other.

import { checkGlb, glbHash, readGlb, storeGlb } from './asset-store';
import type { ExampleAsset } from './engine';
import { putMedia, readMedia } from './media';

export async function installExampleAssets(assets: ExampleAsset[],
  fetchFile: (path: string) => Promise<Uint8Array>): Promise<void> {
  for (const asset of assets) {
    const stored = asset.kind === 'glb' ? await readGlb(asset.id) : await readMedia(asset.id);
    if (stored) continue;
    const bytes = await fetchFile(asset.file);
    if (await glbHash(bytes) !== asset.id) {
      throw new Error(asset.name + ' does not match this build; rebuild the assets.');
    }
    if (asset.kind === 'glb') {
      checkGlb(bytes);
      await storeGlb(asset.id, bytes, asset.name);
    } else {
      await putMedia(asset.id, { bytes, type: asset.media_type, name: asset.name });
    }
  }
}
