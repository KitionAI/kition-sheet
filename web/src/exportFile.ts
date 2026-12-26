/**
 * File › Save as Kition Sheet and File › Export › Excel Workbook: the workbook in its other format,
 * written as a new file beside it by the host (`host/write` mode `export`, Kit UI protocol). The
 * editor runs in the host's page, where it cannot write files itself; only the host's answer says
 * the file was written, and the path it answers is the one the host chose (it never replaces a
 * file). Every other format, an Excel template (`.xltx`) among them, is File › Export…, the editor
 * frame's export dialog.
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
 * File › Save as Kition Sheet (an Excel workbook open) and File › Export › Excel Workbook (a
 * `.ksheet` open): the workbook in its other format, written beside it through the host. After
 * Save as Kition Sheet the host opens the `.ksheet` in this tab; after an export the workbook open
 * stays as it is. Each row is a kit command (`kit:`) and the extension it writes.
 */
export const COPY_ROWS: ReadonlyMap<string, string> = new Map([
  ['kit:saveAsKsheet', 'ksheet'],
  ['kit:exportXlsx', 'xlsx'],
])

/** The Excel formats a workbook can be opened from and saved as Kition Sheet's own. */
const EXCEL = ['xlsx', 'xlsm', 'xltx', 'xltm', 'xls', 'xlsb', 'ods', 'csv']

/** A copy row, labelled by its string's key: a row, or a submenu of rows. */
export type CopyRow = { label: string; command: string } | { label: string; rows: readonly CopyRow[] }

/** The copy rows for the workbook at `path`, by its extension (labels are string keys). */
export function copyRows(path: string): CopyRow[] {
  const ext = path.includes('.') ? path.slice(path.lastIndexOf('.') + 1).toLowerCase() : ''
  if (EXCEL.includes(ext)) return [{ label: 'saveAsKsheet', command: 'kit:saveAsKsheet' }]
  if (ext === 'ksheet') return [{ label: 'exportAs', rows: [{ label: 'excelWorkbook', command: 'kit:exportXlsx' }] }]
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
 * The workbook as an Excel workbook, by the command the export dialog and an agent run
 * (`file.export`): the engine tells the person what of the workbook that file leaves out (its
 * notice, `lossNotice.ts`). `run`: the session's, which answers JSON text.
 */
export async function exportedXlsx(run: (command: string, params: Record<string, unknown>) => Promise<string | null>): Promise<Uint8Array> {
  const text = await run('file.export', { format: 'xlsx' })
  if (text === null) throw new Error('the export did not run')
  const { data } = JSON.parse(text) as { data: string }
  return Uint8Array.from(atob(data), (character) => character.charCodeAt(0))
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
