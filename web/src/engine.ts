import type { HostConnection, KitModuleManifest } from '@kition/sdk/editor'
import kit from '../../kit.json'

/**
 * The engine, from this package's own folder. The host's `document.comments` says who the person
 * is and whether they may only comment: they write comments as themselves, edit only their own
 * text, and a commenter deletes and moves only their own threads (decisions D4, D5) but resolves
 * and reopens any (KitCommon CM-C12).
 */
export function engineManifest(host?: HostConnection): KitModuleManifest {
  const comments = host?.init.document.comments
  const commenter = host?.readOnly === true && comments?.canComment === true
  return {
    kitId: 'kit.sheet',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_sheet_kit',
    documentClass: 'SheetDocument',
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
    // Korean, given to the engine right after a workbook opens (opening does not wait for it), so a
    // sheet not shown yet has it too in an export; the grid is then painted once more.
    lazyFonts: [new URL('./fonts/NanumGothic-Regular.ttf', document.baseURI).href],
    // What a commenter's read-only session runs (kit.json `collaboration.comments.commands`).
    commentCommands: kit.collaboration.comments.commands,
    // No `collaboration` for the editor: it reads only `comments.home`, and Sheet has none (a CSV or TSV keeps
    // no comments), so every comments part is a mirror.
    setup: [
      ...(comments?.me || comments?.name ? [{ method: 'setCommentIdentity', args: [comments.me ?? '', comments.name ?? ''] }] : []),
      ...(commenter ? [{ method: 'setCommentOnly', args: [true] }] : []),
    ],
  }
}
