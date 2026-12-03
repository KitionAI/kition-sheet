/**
 * File › Save as Template (保存为模板): the engine writes the workbook as an Excel template
 * (`file.export` with `format: xltx`, answered as base64) and the host writes it as a new file in
 * the workbook's folder, under the name the person gave (`host/write` mode `export`, Kit UI
 * protocol). The editor runs in the host's page, where it cannot write files itself; only the
 * host's answer says the file was written, and the path it answers is the one the host chose (it
 * never replaces a file). Every other format is File › Export…, the editor frame's export dialog.
 */

/** What `file.export` answers. */
export type ExportAnswer = { format: string; extension: string; mime: string; bytes: number; data: string }

/** What saving a template needs of the host connection. */
export type TemplateHost = {
  init: { document: { path: string; name: string } }
  exportFile: (path: string, bytes: Uint8Array) => Promise<string>
}

/** Longest file name (characters, before the extension) a template gets. */
export const MAX_NAME = 80

/** A name as a file name: characters files cannot have become `_`, spaces at the ends go, long names are cut. */
export function cleanName(text: string): string {
  return [...text.replace(/[\\/:*?"<>|]/g, '_').trim()].slice(0, MAX_NAME).join('').trim()
}

/** The template's workspace path: in the workbook's folder, under the name the person gave (the workbook's by default). */
export function templatePath(documentPath: string, documentName: string, name: string | null = null): string {
  const folder = documentPath.includes('/') ? documentPath.slice(0, documentPath.lastIndexOf('/') + 1) : ''
  const own = documentName || documentPath.slice(documentPath.lastIndexOf('/') + 1)
  const stem = cleanName(name ?? own.replace(/\.[^.]+$/, '')) || 'Book'
  return `${folder}${stem}.xltx`
}

/** The file's bytes from the engine's base64. */
export function decodeBase64(text: string): Uint8Array {
  const binary = atob(text)
  const bytes = new Uint8Array(binary.length)
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index)
  return bytes
}

/** Checks the engine's answer: a template, with its bytes. */
export function parseAnswer(text: string): ExportAnswer {
  const answer = JSON.parse(text) as Partial<ExportAnswer> | null
  if (!answer || typeof answer.data !== 'string' || answer.extension !== 'xltx') throw new Error('the engine answered no XLTX file')
  return answer as ExportAnswer
}

/**
 * Saves the workbook as a template named `name`: the engine's bytes (`execute`, which throws the
 * engine's error), written by the host (which throws the host's). Answers the path the host wrote.
 */
export async function saveTemplate(execute: (id: string, params: Record<string, unknown>) => Promise<string>, host: TemplateHost, name: string | null = null): Promise<string> {
  const answer = parseAnswer(await execute('file.export', { format: 'xltx' }))
  const { path, name: own } = host.init.document
  return host.exportFile(templatePath(path, own, name), decodeBase64(answer.data))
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
 * Writes the workbook as `extension` beside it: the engine's bytes (`bytesAs`, which throws the
 * engine's error), written by the host (which throws the host's). Answers the path the host wrote.
 */
export async function writeCopy(bytesAs: (name: string) => Promise<Uint8Array>, host: TemplateHost, extension: string): Promise<string> {
  const { path, name } = host.init.document
  return host.exportFile(copyPath(path, name, extension), await bytesAs(`Book.${extension}`))
}
