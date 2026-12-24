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
    // Chinese, Korean, a Kai face for 楷体, and the metric-compatible stand-ins for the common Windows
    // fonts, so cell text takes the width those fonts give it. The engine knows what each file holds
    // and asks for the ones a workbook's text needs (build-engine.sh copies them from kition-fonts).
    packageFonts: new URL('./fonts/', document.baseURI).href,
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
