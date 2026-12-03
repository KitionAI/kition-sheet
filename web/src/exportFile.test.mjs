// File › Save as Template: the engine's bytes go to the host, which writes the new template under
// the name the person gave; success only when the host answers, and the host's error otherwise.
import test from 'node:test'
import assert from 'node:assert/strict'
import { COPY_ROWS, copyPath, copyRows, decodeBase64, parseAnswer, saveTemplate, templatePath, writeCopy } from './exportFile.ts'

const XLTX = Buffer.from('PK template').toString('base64')

test('names the template as the person did, in the workbook\'s folder', () => {
  assert.equal(templatePath('Finance/Sales.xlsx', 'Sales.xlsx'), 'Finance/Sales.xltx')
  assert.equal(templatePath('', '', null), 'Book.xltx')
  // A template is named by the person: unsafe characters become _, the ends are trimmed, 80 characters at most.
  assert.equal(templatePath('a/Plan.xlsx', 'Plan.xlsx', '  月报/模板*  '), 'a/月报_模板_.xltx')
  assert.equal(templatePath('Plan.xlsx', 'Plan.xlsx', 'x'.repeat(100)), `${'x'.repeat(80)}.xltx`)
})

test('decodes the base64 the engine answers', () => {
  assert.equal(new TextDecoder().decode(decodeBase64(XLTX)), 'PK template')
})

test('refuses an answer without the template asked for', () => {
  assert.throws(() => parseAnswer('null'), /no XLTX file/)
  assert.throws(() => parseAnswer(JSON.stringify({ extension: 'pdf', data: XLTX })), /no XLTX file/)
  assert.equal(parseAnswer(JSON.stringify({ format: 'xltx', extension: 'xltx', mime: 'x', bytes: 11, data: XLTX })).data, XLTX)
})

const engine = (calls) => async (id, params) => {
  calls.push([id, params])
  return JSON.stringify({ format: params.format, extension: params.format, mime: 'x', bytes: 11, data: XLTX })
}

test('hands the bytes to the host and answers the path the host wrote', async () => {
  const calls = []
  const writes = []
  const host = { init: { document: { path: 'Finance/Sales.xlsx', name: 'Sales.xlsx' } }, exportFile: async (path, bytes) => (writes.push([path, bytes]), `${path} (host)`) }
  assert.equal(await saveTemplate(engine(calls), host, 'Monthly'), 'Finance/Monthly.xltx (host)')
  assert.deepEqual(calls[0], ['file.export', { format: 'xltx' }])
  assert.equal(new TextDecoder().decode(writes[0][1]), 'PK template')
})

test('the host\'s refusal and the engine\'s error reach the caller', async () => {
  const host = { init: { document: { path: 'S.xlsx', name: 'S.xlsx' } }, exportFile: async () => { throw new Error('the disk is full') } }
  await assert.rejects(saveTemplate(engine([]), host, 'T'), /the disk is full/)
  const failing = async () => { throw new Error('no workbook is open') }
  let wrote = false
  await assert.rejects(saveTemplate(failing, { ...host, exportFile: async () => { wrote = true; return '' } }, 'T'), /no workbook is open/)
  assert.equal(wrote, false, 'nothing reaches the host when the engine fails')
})

// File › Save as Kition Sheet / Export › Excel Workbook: the workbook in its other format, beside it.
test('offers the other format by the open workbook\'s extension', () => {
  assert.deepEqual(copyRows('Finance/Sales.xlsx'), [{ label: 'saveAsKsheet', command: 'kit:saveAsKsheet' }])
  assert.deepEqual(copyRows('Old.XLS'), [{ label: 'saveAsKsheet', command: 'kit:saveAsKsheet' }])
  assert.deepEqual(copyRows('Plan.ksheet'), [{ label: 'exportAs', rows: [{ label: 'excelWorkbook', command: 'kit:exportXlsx' }] }])
  assert.deepEqual(copyRows('notes.txt'), [])
  assert.equal(COPY_ROWS.get('kit:saveAsKsheet'), 'ksheet')
  assert.equal(COPY_ROWS.get('kit:exportXlsx'), 'xlsx')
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
