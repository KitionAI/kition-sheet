import test from 'node:test'
import assert from 'node:assert/strict'
import { COPY_ROWS, copyPath, copyRows, exportedXlsx, writeCopy } from './exportFile.ts'

// File › Save as Kition Sheet / Export › Excel Workbook: the workbook in its other format, beside it.
test('offers the other format by the open workbook\'s extension', () => {
  assert.deepEqual(copyRows('Finance/Sales.xlsx'), [{ label: 'saveAsKsheet', command: 'kit:saveAsKsheet' }])
  assert.deepEqual(copyRows('Old.XLS'), [{ label: 'saveAsKsheet', command: 'kit:saveAsKsheet' }])
  assert.deepEqual(copyRows('Plan.ksheet'), [{ label: 'exportAs', rows: [{ label: 'excelWorkbook', command: 'kit:exportXlsx' }] }])
  assert.deepEqual(copyRows('notes.txt'), [])
  assert.equal(COPY_ROWS.get('kit:saveAsKsheet'), 'ksheet')
  assert.equal(COPY_ROWS.get('kit:exportXlsx'), 'xlsx')
})

// regressions/issue-export-ksheet-as-xlsx
test('exports the Excel workbook by the command that says what it leaves out', async () => {
  const asked = []
  const run = async (command, params) => (asked.push([command, params]), JSON.stringify({ format: 'xlsx', data: btoa('PK\u0003\u00ff'), note: 'left out' }))
  assert.deepEqual([...await exportedXlsx(run)], [0x50, 0x4b, 3, 0xff])
  assert.deepEqual(asked, [['file.export', { format: 'xlsx' }]])
  await assert.rejects(exportedXlsx(async () => { throw new Error('1 pictures of this workbook have not arrived') }), /have not arrived/)
  await assert.rejects(exportedXlsx(async () => null), /did not run/)
})

test('writes the copy beside the workbook, under its name, through the host', async () => {
  assert.equal(copyPath('Finance/Sales.xlsx', 'Sales.xlsx', 'ksheet'), 'Finance/Sales.ksheet')
  assert.equal(copyPath('Plan.ksheet', '', 'xlsx'), 'Plan.xlsx')
  const asked = []
  const written = []
  const host = { init: { document: { path: 'a/Plan.ksheet', name: 'Plan.ksheet' } }, exportFile: async (path, bytes) => (written.push([path, bytes.length]), `${path}`) }
  const path = await writeCopy(async (name) => (asked.push(name), new Uint8Array(4)), host, 'xlsx')
  assert.equal(path, 'a/Plan.xlsx')
  assert.deepEqual(asked, ['Book.xlsx'])
  assert.deepEqual(written, [['a/Plan.xlsx', 4]])
  await assert.rejects(writeCopy(async () => { throw new Error('engine said no') }, host, 'ksheet'), /engine said no/)
})

// sheet.file.ksheet/convert, KitCommon CM-F7: the export dialog is the one way to export.
test('no row of the File menu exports in one format', () => {
  for (const path of ['Plan.ksheet', 'Sales.xlsx', 'Old.xls', 'rows.csv']) {
    const rows = JSON.stringify(copyRows(path))
    assert.ok(!/export/i.test(rows), `${path}: ${rows}`)
  }
  assert.deepEqual([...COPY_ROWS.keys()], ['kit:saveAsKsheet'])
})
