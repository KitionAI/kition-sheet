/**
 * File › Save as Kition Sheet: the workbook in the kit's own format, written as a new file beside it
 * by the host (`host/write` mode `export`, Kit UI protocol). The editor runs in the host's page,
 * where it cannot write files itself; only the host's answer says the file was written, and the path
 * it answers is the one the host chose (it never replaces a file). Every export, a `.ksheet` as an
 * Excel workbook among them, is File › Export, the editor frame's export dialog.
 */

/** What writing a copy needs of the host connection. */
export type CopyHost = {
  init: { document: { path: string; name: string } }
  exportFile: (path: string, bytes: Uint8Array) => Promise<string>
}

/** What writing a copy needs of the workbook's assets (`WorkbookAssets`): stored, and here. */
export type CopyAssets = { keep: () => Promise<void>; fetch: () => Promise<unknown> }

/** Longest file name (characters, before the extension) a copy gets. */
const MAX_NAME = 80

/** A name as a file name: characters files cannot have become `_`, spaces at the ends go, long names are cut. */
function cleanName(text: string): string {
  return [...text.replace(/[\\/:*?"<>|]/g, '_').trim()].slice(0, MAX_NAME).join('').trim()
}

/**
 * File › Save as Kition Sheet (an Excel workbook open), after which the host opens the `.ksheet` in
 * this tab. Each row is a kit command (`kit:`) and the extension it writes.
 */
export const COPY_ROWS: ReadonlyMap<string, string> = new Map([['kit:saveAsKsheet', 'ksheet']])

/** The Excel formats a workbook can be opened from and saved as Kition Sheet's own. */
const EXCEL = ['xlsx', 'xlsm', 'xltx', 'xltm', 'xls', 'xlsb', 'ods', 'csv']

/** A copy row, labelled by its string's key. */
export type CopyRow = { label: string; command: string }

/** The copy rows for the workbook at `path`, by its extension (labels are string keys). */
export function copyRows(path: string): CopyRow[] {
  const ext = path.includes('.') ? path.slice(path.lastIndexOf('.') + 1).toLowerCase() : ''
  if (EXCEL.includes(ext)) return [{ label: 'saveAsKsheet', command: 'kit:saveAsKsheet' }]
  return []
}

/** The copy's workspace path: in the workbook's folder, under the workbook's name, with `extension`. */
export function copyPath(documentPath: string, documentName: string, extension: string): string {
  const folder = documentPath.includes('/') ? documentPath.slice(0, documentPath.lastIndexOf('/') + 1) : ''
  const own = documentName || documentPath.slice(documentPath.lastIndexOf('/') + 1)
  const stem = cleanName(own.replace(/\.[^.]+$/, '')) || 'Book'
  return `${folder}${stem}.${extension}`
}

/**
 * Writes the workbook as `extension` beside it: the engine's bytes (`bytesAs`, which throws the
 * engine's error), written by the host (which throws the host's). Answers the path the host wrote.
 * A `.ksheet` only names the workbook's pictures: the host's store has them first, or nothing is
 * written. Any other file carries them: the ones on their way are waited for (the engine refuses
 * a copy that would still lack some).
 */
export async function writeCopy(bytesAs: (name: string) => Promise<Uint8Array>, host: CopyHost, extension: string, assets?: CopyAssets): Promise<string> {
  const { path, name } = host.init.document
  await (extension === 'ksheet' ? assets?.keep() : assets?.fetch())
  return host.exportFile(copyPath(path, name, extension), await bytesAs(`Book.${extension}`))
}
