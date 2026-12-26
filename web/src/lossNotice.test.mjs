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

test('another notice is no loss', () => {
  assert.equal(lossNotice('Nothing to paste.', (line) => line), null)
})
