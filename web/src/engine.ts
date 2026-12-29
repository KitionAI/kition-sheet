import { hostKeepsAssets, type HostConnection, type KitModuleManifest } from '@kition/base/editor'
import kit from '../../kit.json'

/**
 * The engine, from this package's own folder; its fonts are files the kit brings
 * (`resources.lock.json`), each read once a workbook's text needs it. The host's `document.comments` says who the person
 * is and whether they may only comment: they write comments as themselves, edit only their own
 * text, and a commenter deletes and moves only their own threads (decisions D4, D5) but resolves
 * and reopens any (KitCommon CM-C12). A host that keeps no attachments is told too: a paste from
 * another workbook brings no pictures there.
 */
export function engineManifest(host?: HostConnection): KitModuleManifest {
  const comments = host?.init.document.comments
  const commenter = host?.readOnly === true && comments?.canComment === true
  return {
    kitId: 'kit.sheet',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_sheet_kit',
    documentClass: 'SheetDocument',
    // What a commenter's read-only session runs (kit.json `collaboration.comments.commands`).
    commentCommands: kit.collaboration.comments.commands,
    // No `collaboration` for the editor: it reads only `comments.home`, and Sheet has none (a CSV or TSV keeps
    // no comments), so every comments part is a mirror.
    setup: [
      ...(comments?.me || comments?.name ? [{ method: 'setCommentIdentity', args: [comments.me ?? '', comments.name ?? ''] }] : []),
      ...(commenter ? [{ method: 'setCommentOnly', args: [true] }] : []),
      ...(host && !hostKeepsAssets(host) ? [{ method: 'setKeepsAssets', args: [false] }] : []),
    ],
  }
}
