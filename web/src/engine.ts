import type { KitModuleManifest } from '@kition/sdk/editor'
import kit from '../../kit.json'

/** The engine, from this package's own folder. */
export function engineManifest(hostComments = false): KitModuleManifest {
  return {
    kitId: 'kit.sheet',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_sheet_kit',
    documentClass: 'SheetDocument',
    ...(hostComments ? { setup: [{ method: 'protectFileComments', args: [] }] } : {}),
    // The web build embeds no CJK face: Chinese, and the metric-compatible stand-ins for the common
    // Windows fonts, so cell text takes the width those fonts give it, copied from
    // kition-fonts by build-engine.sh.
    fonts: [
      'DroidSansFallbackFull.ttf',
      'Carlito-Regular.ttf',
      'Carlito-Bold.ttf',
      'Carlito-Italic.ttf',
      'Carlito-BoldItalic.ttf',
      'Caladea-Regular.ttf',
      'Caladea-Bold.ttf',
      'Caladea-Italic.ttf',
      'Caladea-BoldItalic.ttf',
      'Arimo-Variable.ttf',
      'Arimo-Italic-Variable.ttf',
      'Tinos-Regular.ttf',
      'Tinos-Bold.ttf',
      'Tinos-Italic.ttf',
      'Cousine-Regular.ttf',
      // 楷体's open counterpart: a Kai face (kition-fonts has no open Song or FangSong face).
      'MaShanZheng-Regular.ttf',
    ].map((file) => new URL(`./fonts/${file}`, document.baseURI).href),
    // What a commenter's read-only session runs (kit.json `collaboration.comments.commands`).
    commentCommands: kit.collaboration.comments.commands,
  }
}
