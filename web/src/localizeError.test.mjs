// The engine's messages in the editor's language: a whole message through PHRASES, a
// message with a varying part (a file's name, a reason) through the catalog's `error…` keys, an
// agent's step prefix dropped, and English left as the engine says it.
import test from 'node:test'
import assert from 'node:assert/strict'
import { CATALOGS, PHRASES, localizeError } from './strings.ts'

/** The editor's `t` and `phrase` for a locale, as kit-editor makes them from the catalogs. */
function strings(locale) {
  const catalog = CATALOGS[locale]
  const t = (key, params = {}) => (key in catalog ? catalog[key].replace(/\{(\w+)\}/g, (_, name) => String(params[name] ?? `{${name}}`)) : key)
  const phrase = (text) => PHRASES[locale]?.[text] ?? text
  return { t, phrase }
}

test('a refusal the engine words whole is shown in Chinese', () => {
  const { t, phrase } = strings('zh-CN')
  assert.equal(localizeError(phrase, t, new Error("A table can't overlap another table.")), '表格不能与另一个表格重叠。')
  assert.equal(localizeError(phrase, t, "This action won't work on multiple selections."), '不能对多重选定区域使用此命令。')
})

test('a change a protected sheet refuses says how to go on, in English too', () => {
  for (const english of ["The cell or chart you're trying to change is on a protected sheet.", "The cell you're trying to change is on a protected sheet."]) {
    for (const [locale, review, unprotect] of [['en-US', 'Review', 'Unprotect Sheet'], ['zh-CN', '审阅', '撤销工作表保护']]) {
      const { t, phrase } = strings(locale)
      const told = localizeError(phrase, t, english)
      assert.ok(told.includes(review) && told.includes(unprotect), told)
      assert.equal(phrase('Unprotect Sheet'), unprotect, 'named as the button is')
    }
  }
})

test('a pivot table that would grow over cells in use names one of them, and no parameter', () => {
  for (const [locale, words] of [['en-US', /^The pivot table needs .* such as Sales!D5\. /], ['zh-CN', /^数据透视表.*Sales!D5/]]) {
    const { t, phrase } = strings(locale)
    const told = localizeError(phrase, t, "There's already data in Sales!D5. Do you want to replace it? (Run again with replace: true to overwrite.)")
    assert.match(told, words)
    assert.doesNotMatch(told, /replace: true/)
  }
})

test('open failures name the file in Chinese, with what it is', () => {
  const { t, phrase } = strings('zh-CN')
  assert.equal(localizeError(phrase, t, "'空白.xlsx' is empty (0 bytes): there is no workbook in it."), '“空白.xlsx”是空文件（0 字节），其中没有工作簿。')
  assert.equal(localizeError(phrase, t, "'报告.xlsx' is a PDF document, not a spreadsheet."), '“报告.xlsx”是PDF 文档，不是表格文件。')
  assert.match(localizeError(phrase, t, "'预算.xlsx' is password-protected. Kition Sheet can't open encrypted workbooks yet; remove the password in the app that set it and try again."), /“预算.xlsx”已设置密码保护/)
  assert.match(localizeError(phrase, t, "'预算.xlsx' is password-protected and can't be read: the encrypted package is truncated."), /“预算.xlsx”已设置密码保护，但是无法读取/)
})

test('a refusal wrapped by the command or an agent step keeps its translated reason', () => {
  const { t, phrase } = strings('zh-CN')
  assert.equal(localizeError(phrase, t, 'command `cell.merge` is not available right now: The workbook is protected and cannot be changed.'), '命令现在不可用：工作簿受保护，不能更改。')
  assert.equal(localizeError(phrase, t, 'step 1 (`edit.paste`) failed: Nothing to paste.'), '没有可粘贴的内容。')
})

test('English stays as the engine says it, and an unknown message is left alone', () => {
  const { t, phrase } = strings('en-US')
  const empty = "'Book.xlsx' is empty (0 bytes): there is no workbook in it."
  assert.equal(localizeError(phrase, t, empty), empty)
  assert.equal(localizeError(phrase, t, 'command `x.y` is not available right now: why'), 'command `x.y` is not available right now: why')
  const zh = strings('zh-CN')
  assert.equal(localizeError(zh.phrase, zh.t, 'Something new happened.'), 'Something new happened.')
})

test('a refused move names the merge and the covered destination in both languages', () => {
  const message = 'The merged cells A1:B1 would hide the value at B1. Unmerge them first or choose another destination.'
  const en = strings('en-US')
  assert.equal(localizeError(en.phrase, en.t, message), message)
  const zh = strings('zh-CN')
  assert.equal(localizeError(zh.phrase, zh.t, 'step 0 (`edit.moveCells`) failed: ' + message), '合并区域 A1:B1 会遮住 B1 的内容。请先取消合并，或换一个位置。')
})

test('a fill that would show a hidden formula is refused in both languages', () => {
  const message = "The formula in B1 is hidden, so it can't be filled without its format."
  const [en, zh] = [strings('en-US'), strings('zh-CN')]
  assert.equal(localizeError(en.phrase, en.t, message), message)
  assert.equal(localizeError(zh.phrase, zh.t, 'step 0 (`edit.autoFill`) failed: ' + message), 'B1 的公式已隐藏，不能只填充公式而不带格式。')
})

test('a refused paste of cut cells says what to do in both languages', () => {
  const [en, zh] = [strings('en-US'), strings('zh-CN')]
  for (const [message, chinese] of [
    [
      "The value at 'My Data'!B1 would be lost: the operation can't combine it with what B4 holds. Choose another destination, or paste without the operation.",
      "'My Data'!B1 的内容无法与 B4 中的内容进行运算，粘贴后会丢失。请换一个位置，或不使用运算粘贴。",
    ],
    [
      "The formula in 'My Data'!B1 can't be read, so it can't be moved. Correct it, or move the other cells alone.",
      "'My Data'!B1 的公式无法识别，因此不能移动。请改正公式，或只移动其他单元格。",
    ],
    ['The cut cells have changed since they were cut. Cut them again.', '剪切的单元格在剪切之后有改动。请重新剪切。'],
    [
      "The sheet these cells came from has another name or place now, was deleted, or can't be told from the others. Cut or copy the cells again.",
      '这些单元格所在的工作表已改名、换了位置、被删除，或无法与其他工作表区分。请重新剪切或复制。',
    ],
  ]) {
    assert.equal(localizeError(en.phrase, en.t, message), message)
    assert.equal(localizeError(zh.phrase, zh.t, 'step 0 (`edit.pasteSpecial`) failed: ' + message), chinese)
  }
})

test('a refused paste that brings merged cells asks for another destination alone', () => {
  const message = 'The merged cells C1:D1 would hide the value at D1. Choose another destination.'
  const [en, zh] = [strings('en-US'), strings('zh-CN')]
  assert.equal(localizeError(en.phrase, en.t, message), message)
  assert.equal(localizeError(zh.phrase, zh.t, 'step 0 (`edit.pasteSpecial`) failed: ' + message), '合并区域 C1:D1 会遮住 D1 的内容。请换一个位置。')
})

test('cells that would move a part of merged cells or of a header are refused in both languages', () => {
  const [en, zh] = [strings('en-US'), strings('zh-CN')]
  for (const [message, chinese] of [
    [
      'Only a part of the merged cells D7:F10 would move. Unmerge them first, or insert or delete whole rows or columns.',
      '合并区域 D7:F10 只有一部分会移动。请先取消合并，或插入、删除整行或整列。',
    ],
    [
      'Only a part of the header of the table Sales 2026 would move. Insert or delete whole rows or columns instead.',
      '表格 Sales 2026 的标题行只有一部分会移动。请改为插入或删除整行或整列。',
    ],
    [
      'The merged cells E4:F4 would move into the table 销售. Unmerge them first, or insert or delete whole rows or columns.',
      '合并区域 E4:F4 会移到表格 销售 里。请先取消合并，或插入、删除整行或整列。',
    ],
    ['The table Costs would move into the table Sales 2026. Insert or delete whole rows or columns instead.', '表格 Costs 会移到表格 Sales 2026 里。请改为插入或删除整行或整列。'],
  ]) {
    assert.equal(localizeError(en.phrase, en.t, message), message)
    assert.equal(localizeError(zh.phrase, zh.t, message), chinese)
  }
})

test('the reason a formula is refused for is in the language of the editor', () => {
  const [en, zh] = [strings('en-US'), strings('zh-CN')]
  for (const [reason, chinese] of [
    ['unexpected `)`', '“)”的位置不对'],
    ['unexpected space', '空格的位置不对'],
    ['unexpected `"1 or 2, `"`', '“"1 or 2, `"”的位置不对'],
    ['expected `)`, found end of formula', '这里应为“)”，却是公式结尾'],
    ['expected `,`, `;` or `}`, found `(`', '这里应为“,”、“;”或“}”，却是“(”'],
    ['unterminated text', '文本缺少右引号'],
    ['unexpected character `§`', '不能使用字符“§”'],
    ['ROUND takes 2 arguments, not 1', 'ROUND 的参数个数不对：应为 2 个，现有 1 个'],
    ['TODAY takes no arguments, not 1', 'TODAY 的参数个数不对：不应有参数，现有 1 个'],
    ['SUM takes at least 1 argument, not 0', 'SUM 的参数个数不对：至少 1 个，现有 0 个'],
    ['VLOOKUP takes 3 to 4 arguments, not 2', 'VLOOKUP 的参数个数不对：应为 3 到 4 个，现有 2 个'],
  ]) {
    const message = `There's a problem with this formula: ${reason}`
    assert.equal(localizeError(en.phrase, en.t, message), message)
    assert.equal(localizeError(zh.phrase, zh.t, 'step 0 (`cell.input`) failed: ' + message), `公式存在错误：${chinese}`)
  }
})

test('what a pivot table, a table or a size refuses is in the language of the editor', () => {
  const [en, zh] = [strings('en-US'), strings('zh-CN')]
  for (const [message, chinese] of [
    ['A pivot table can have at most 32 row and column fields.', '数据透视表最多可以有 32 个行字段和列字段。'],
    ['A pivot table report cannot overlap a table.', '数据透视表不能与表格重叠。'],
    ['The table needs a header row to be used as a pivot table source.', '表格要有标题行，才能用作数据透视表的数据源。'],
    ['Cannot group that selection.', '选定区域不能分组。'],
    ['A table style named “Ledger” already exists. Enter another name.', '已有名为“Ledger”的表格样式。请输入其他名称。'],
    ['Row height must be between 0 and 409.5 points.', '行高必须介于 0 到 409.5 磅之间。'],
  ]) {
    assert.equal(localizeError(en.phrase, en.t, message), message)
    assert.equal(localizeError(zh.phrase, zh.t, message), chinese)
  }
  const refused = 'command `table.insert` is not available right now: select one range (not several) to format as a table'
  assert.equal(localizeError(zh.phrase, zh.t, refused), '命令现在不可用：只能选定一个区域来套用表格样式，不能选定多个区域')
})

test('a refusal written for an agent tells a person what to do, without the names of parameters', () => {
  const [en, zh] = [strings('en-US'), strings('zh-CN')]
  for (const [message, english, chinese] of [
    ['invalid parameters for `pivot.moveField`: no field `Region` in the source data', 'The data of this pivot table has no field “Region”.', '此数据透视表的数据源中没有“Region”字段。'],
    ["invalid parameters for `pivot.moveField`: `City` isn't in the rows area", '“City” is no longer where it was in the pivot table.', '“City”已不在数据透视表的原位置。'],
    ["invalid parameters for `pivot.removeField`: `City` isn't in the pivot table", '“City” is no longer where it was in the pivot table.', '“City”已不在数据透视表的原位置。'],
    ['invalid parameters for `pivot`: no pivot table `3`', 'This pivot table is no longer in the workbook.', '工作簿中已没有此数据透视表。'],
    ['command `pivot` is not available right now: select a cell in a pivot table (or pass `pivot`)', 'Select a cell in a pivot table first.', '请先选定数据透视表中的一个单元格。'],
    [
      "The reference isn't valid. Select a cell in a range with labeled columns, or pass `source`.",
      "The reference isn't valid. Select a cell in a range with labeled columns.",
      '引用无效。请选定有列标题的数据区域中的一个单元格。',
    ],
    [
      'invalid parameters for `data.dataTable`: no formula to calculate in B1:C1: a data table has its formulas there (with `columnInput`, in the first row of `range` from its second column), nothing was written',
      'There is no formula in B1:C1. A data table calculates with the formulas there: type one, then make the table again.',
      'B1:C1 中没有公式。模拟运算表要用那里的公式来计算：请先输入公式，再建立模拟运算表。',
    ],
  ]) {
    assert.equal(localizeError(en.phrase, en.t, message), english)
    assert.equal(localizeError(zh.phrase, zh.t, message), chinese)
  }
})

test('what the Data and Draw tabs refuse says what to do next, without a command name', () => {
  const [en, zh] = [strings('en-US'), strings('zh-CN')]
  for (const [message, english, chinese] of [
    ['invalid parameters for ``: rows 3:3 of sheet `Sheet1` are in no group: name lines of a group, or make one with data.group', /make one first with Data › Group/, '选定的行或列不在任何分组中。请选择分组中的行或列，或先用“数据 › 组合”创建分组。'],
    ['invalid parameters for `ink.toShape`: no ink stroke to convert', /Draw a stroke first/, '此工作表中没有墨迹。请先画一笔。'],
    ["The criteria label `region 2` doesn't match a column of the list.", /no column named “region 2”/, '列表中没有名为“region 2”的列。条件区域的第一行必须是列表的列标题。'],
    ['invalid parameters for `data.advancedFilter`: the result does not fit on the sheet from XFD9', /from XFD9/, '从 XFD9 开始放不下结果。请选择更靠上或靠左的位置。'],
    ['invalid parameters for `data.consolidate`: no sheet named `North 2`', /no sheet named “North 2”/, '此工作簿中没有名为“North 2”的工作表。'],
    ["We looked at all the data next to your selection and didn't see a pattern for filling in values for you.", /didn't see a pattern/, '已查看选定区域旁的数据，没有找到可以用来填充的规律。'],
  ]) {
    assert.match(localizeError(en.phrase, en.t, message), english)
    assert.equal(localizeError(zh.phrase, zh.t, message), chinese)
  }
})

test('nothing to undo, to redo or to fill from is said in Chinese', () => {
  const { t, phrase } = strings('zh-CN')
  assert.equal(localizeError(phrase, t, 'command `edit.undo` is not available right now: nothing to undo'), '没有可撤销的操作。')
  assert.equal(localizeError(phrase, t, 'command `edit.redo` is not available right now: nothing to redo'), '没有可恢复的操作。')
  for (const edge of ['above row 1', 'below the last row', 'before column A', 'after the last column'])
    assert.equal(localizeError(phrase, t, `Nothing was filled: there are no cells ${edge} to take from.`), '没有填充：那一侧没有可以取用的单元格。')
})
