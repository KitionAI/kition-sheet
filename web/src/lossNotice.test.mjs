// What a file that opened loses is told in the editor's language, each loss by name.
import test from 'node:test'
import assert from 'node:assert/strict'
import { lossNotice } from './lossNotice.ts'
import { CATALOGS, PHRASES, localizeError } from './strings.ts'

const translator = (locale) => {
  const catalog = CATALOGS[locale]
  const t = (key, params = {}) => (key in catalog ? catalog[key].replace(/\{(\w+)\}/g, (_, name) => String(params[name] ?? `{${name}}`)) : key)
  const phrase = (text) => PHRASES[locale]?.[text] ?? text
  return (line) => localizeError(phrase, t, line)
}
const title = 'Not all of this file is in the workbook that opened, and a save may leave it out. Keep a copy of the file if you need it:'
const notice = [title, 'an embedded object (OLE…) was skipped', 'sheet "Plan" is damaged (unexpected end); kept 12 rows', 'sheet "Plan": the pictures in its headers and footers are not kept in the file', 'and 4 more'].join('\n')

test('a loss is told by name, in the editor\'s language', () => {
  assert.deepEqual(lossNotice(notice, translator('en-US')), {
    title,
    description: 'an embedded object (OLE…) was skipped · sheet "Plan" is damaged (unexpected end); kept 12 rows · sheet "Plan": the pictures in its headers and footers are not kept in the file · and 4 more',
  })
  assert.deepEqual(lossNotice(notice, translator('zh-CN')), {
    title: '打开的工作簿没有包含此文件的全部内容，保存后缺少的部分可能会从文件中消失。如果需要，请先保留一份原文件：',
    description: '跳过了一个嵌入对象（OLE 等） · 工作表“Plan”已损坏（unexpected end），只读出了 12 行 · 工作表“Plan”页眉和页脚中的图片不会保留在文件中 · 另有 4 项',
  })
})

// regressions/issue-export-ksheet-as-xlsx
test('what an exported Excel file leaves out is told the same way', () => {
  const exported = [
    'The Excel file does not hold all of this workbook:',
    'The pivot table PivotTable1 on Report is saved as plain cells: its source Sheet1!A1:B3 is not in the workbook, or is too large.',
    'And 2 more, which sheet_check lists.',
    'An Excel file has no code for the error values of these cells, which are saved as others: Sheet1!D1 (#CIRC! → 0), Sheet1!D2 (#SPILL! → #VALUE!).',
    'Icons are saved as rectangles with their name as text: Sheet1 (drawing:1), … (+3).',
  ].join('\n')
  assert.deepEqual(lossNotice(exported, translator('en-US')), {
    title: 'The Excel file does not hold all of this workbook:',
    description: 'The pivot table PivotTable1 on Report is plain cells there: its source Sheet1!A1:B3 is not in the workbook, or is too large · and 2 more · An Excel file has no code for the error values of these cells, which are saved as others: Sheet1!D1 (#CIRC! → 0), Sheet1!D2 (#SPILL! → #VALUE!) · Icons are saved as rectangles with their name as text: Sheet1 (drawing:1), … (+3)',
  })
  assert.deepEqual(lossNotice(exported, translator('zh-CN')), {
    title: '导出的 Excel 文件没有包含此工作簿的全部内容：',
    description: '“Report”上的数据透视表“PivotTable1”已另存为普通单元格：它的源数据 Sheet1!A1:B3 不在工作簿中，或过大 · 另有 2 项 · 以下单元格的错误值在 Excel 文件中没有对应的代码，已另存为其他值：Sheet1!D1 (#CIRC! → 0), Sheet1!D2 (#SPILL! → #VALUE!) · 图标已另存为写有图标名称的矩形：Sheet1 (drawing:1), … (+3)',
  })
})

test('what of the opened file an exported one may lack is told as that', () => {
  const exported = 'The Excel file may not hold all of this workbook:\nMay be left out, of the file that was opened: an embedded object (OLE…) was skipped.'
  assert.deepEqual(lossNotice(exported, translator('zh-CN')), {
    title: '导出的 Excel 文件可能没有包含此工作簿的全部内容：',
    description: '所打开文件中可能没有写入的内容：跳过了一个嵌入对象（OLE 等）',
  })
})

test('another notice is no loss', () => {
  assert.equal(lossNotice('Nothing to paste.', (line) => line), null)
})
