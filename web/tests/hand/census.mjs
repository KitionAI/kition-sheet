// The button census: every button and menu row of every ribbon tab, those that come with a table, an object or a chart
// too, pressed once in the Chinese editor, each from the same state: a cell with a number (or the object) selected, the
// workbook as it opened. A press fails, named, when
// - it is refused, unless EXPECTED says so with the words the person reads (never "missing parameter");
// - what it shows has English words of the editor or the engine in it, or its own name has;
// - nothing changes that a person sees (the grid as drawn, the ribbon and the bars, a menu, a window, a notice),
//   unless EXEMPT has the reason it is rightly silent.
// Greyed ones are counted, not pressed. Of a palette's tiles (colours, symbols, sizes, fonts, styles), which are one
// command with another value, one is pressed.
// node tests/hand/census.mjs [chromium|webkit] [tab…]; without a tab, all of them, in two browsers at a time.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { open, segments } from './harness.mjs'

/** Presses that are rightly refused, and what the person is told. */
const EXPECTED = {
  '开始 › 粘贴 › 粘贴': /没有可粘贴的内容|请按 ⌘V/,
  '开始 › 删除 › 删除工作表': /至少应含有一张可见的工作表/,
  '开始 › 格式 › 隐藏工作表': /至少应含有一张可见的工作表/,
  '开始 › 填充 › 智能填充': /没有找到可以用来填充的规律/,
  '开始 › 填充颜色 — 更多选项 › 确定': /颜色是 # 加三位或六位十六进制数/,
  '开始 › 字体颜色 — 更多选项 › 确定': /颜色是 # 加三位或六位十六进制数/,
  '公式 › 公式求值': /该单元格没有公式/,
}
/** Presses that rightly show nothing in the census's workbook, and why. */
const EXEMPT = {
  '开始 › 边框 › 无框线': 'the cell has no borders',
  '开始 › 字体颜色 — 更多选项 › 自动': 'the text has no colour of its own',
  '开始 › 底端对齐': 'the cell is aligned to the bottom (the button is pressed)',
  '开始 › 合并后居中 › 跨越合并': 'one cell is selected',
  '开始 › 合并后居中 › 合并单元格': 'one cell is selected',
  '开始 › 合并后居中 › 取消合并': 'the cell is not merged',
  '开始 › 条件格式 › 清除规则': 'the cell has no rules',
  '开始 › 格式 › 自动调整行高': 'the row is as high as its text',
  '开始 › 清除 › 清除批注': 'the cell has no comment',
  '开始 › 清除 › 清除超链接': 'the cell has no link',
  '绘图 › 选择': 'it is the tool in hand (the button is pressed)',
  '绘图 › 套索选择': 'it waits for a drag over ink, and selecting is the tool in hand',
  '页面布局 › 上移一层': 'the two objects are in front of the others',
  '公式 › 立即计算': 'every result is as calculated already',
  '公式 › 计算工作表': 'every result is as calculated already',
  '图表设计 › 更改图表类型 › 簇状柱形图': 'the chart is of this type',
  '图表设计 › 图例 › 底部': 'the legend is at the bottom',
  '图表设计 › 趋势线 › 无': 'the chart has no trendline',
  '图表设计 › 误差线 › 无': 'the chart has no error bars',
  '形状格式 › 形状效果 › 无阴影': 'the shape has no shadow',
  '形状格式 › 形状效果 › 无发光': 'the shape has no glow',
  '形状格式 › 转换 › 无转换': 'the text has its own shape',
  '形状格式 › 更改形状 › 矩形': 'the shape is a rectangle',
  '形状格式 › 形状轮廓 › 0.75 磅': 'the outline is this wide',
  '形状格式 › 形状轮廓 › 0.5 磅': 'on this screen it is a pixel wide, as before',
}
/** Words that are the same in Chinese, and those of the census's workbook. */
const SAME = /\b(Kition|Excel|XLSX|XLTX|CSV|PDF|HTML|PNG|Web|XML|URL|Calibri|Cambria|Arial|Aptos|Times New Roman|Courier New|Verdana|Georgia|Helvetica|Tahoma|Consolas|Cmd|Ctrl|Shift|Alt|Delete|https?)\b|[⌘⌃⌥⇧]\+?[A-Z]?/g
const OWN = /#[0-9A-F]{6}\b|Sample( \d)?\.(xlsx|ksheet)|\b(Region|Total|North|South|East|West|Sheet\d|Sample|Sales by quarter|Table\d|Item|Count|Visits|Logo)\b/g
const english = (text) => /[a-z]{3}/i.test(text.replace(SAME, '').replace(OWN, ''))
const han = /[\u4e00-\u9fff]/

/** The tabs, and where each is pressed from. */
const TABS = [
  ['File', 'cell'],
  ['home', 'cell'],
  ['insert', 'cell'],
  ['draw', 'cell'],
  ['pageLayout', 'cell'],
  ['formulas', 'cell'],
  ['data', 'cell'],
  ['review', 'cell'],
  ['view', 'cell'],
  ['tableDesign', 'table'],
  ['shapeFormat', 'shape'],
  ['chartDesign', 'chart'],
  // Page Layout arranges the objects selected.
  ['pageLayout', 'objects', /^sheet-cmd-arrange\./],
]
const PLACES = { cell: ['B3'], table: ['E12'], shape: ['A12'], chart: ['J9'], objects: ['A12', 'B15'] }
/** A cell away from them all. */
const AWAY = 'G20'

/** What the census reads and waits for in the editor's page, without a picture of it. */
const CENSUS = () => {
  const still = document.createElement('style')
  // Menus and notices come and go at once; a tooltip under the pointer is no answer, nor is the status bar's word that the
  // workbook has changes.
  still.textContent = '*{transition:none!important;animation:none!important;caret-color:transparent!important}[role=tooltip],.kui-tooltip,[data-testid$="-unsaved"],[data-testid$="-edited"]{display:none!important}'
  document.head.append(still)
  const seen = (element) => element.getClientRects().length > 0
  const all = (query, within = document) => [...within.querySelectorAll(query)].filter(seen)
  const flat = (text) => (text ?? '').trim().replace(/\s+/g, ' ')
  const name = (element) => flat(element.getAttribute('aria-label') || element.innerText || element.closest('label')?.innerText || element.title)
  const off = (element) => element.disabled === true || element.getAttribute('aria-disabled') === 'true'
  const OVER = '[role=menu], [role=listbox], [role=dialog], [role=alertdialog], .kui-popover'
  const over = () => all(OVER).filter((box, _index, boxes) => !boxes.some((other) => other !== box && other.contains(box)))
  const HELD = '[aria-pressed], [aria-selected], [aria-checked], [data-color], input, select, textarea'
  const words = () => {
    const held = all(HELD).filter((element) => element.getAttribute('data-testid') !== 'kit-status')
    return document.body.innerText + held.map((element) => `|${['aria-pressed', 'aria-selected', 'aria-checked', 'data-color'].map((key) => element.getAttribute(key) ?? '').join()}${element.type === 'checkbox' ? element.checked : (element.value ?? '')}`).join('')
  }
  const drawn = () => {
    let hash = 0
    for (const canvas of all('canvas')) {
      const pixels = new Uint32Array(canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data.buffer)
      for (let index = 0; index < pixels.length; index += 1) {
        hash = Math.imul(hash ^ pixels[index], 0x5bd1e995)
        hash ^= hash >>> 15
      }
    }
    return hash
  }
  const look = () => ({ words: words(), drawn: drawn() })
  const same = (one, other) => one.words === other.words && one.drawn === other.drawn
  const next = () => new Promise((done) => setTimeout(done, 16))
  const RIBBON = '.kui-ribbon-body .kui-ribbon-group'
  const controls = (place) => {
    if (place === 'ribbon') return all(`${RIBBON} button, ${RIBBON} input[type=checkbox], ${RIBBON} select`)
    const box = over()[place]
    return box ? all('button, [role^=menuitem], [role=option]', box) : []
  }
  window.census = {
    base: null,
    away: null,
    controls: (place) => controls(place).map((element) => ({
      id: element.dataset.testid ?? '',
      name: name(element),
      off: off(element),
      kind: element.tagName === 'SELECT' ? 'select' : element.getAttribute('role') ?? (element.type === 'checkbox' ? 'checkbox' : 'button'),
      opens: element.getAttribute('aria-haspopup') != null,
    })),
    /** Where to press the control, once it is there and nothing is over it; else `why` it cannot be pressed. */
    async at(place, wanted) {
      let why = ''
      for (const end = performance.now() + 3000; performance.now() < end; await next()) {
        const element = controls(place).filter((item) => (item.dataset.testid ?? '') === wanted.id && name(item) === wanted.name)[wanted.nth]
        if (!element) {
          why = `not among ${controls(place).length} there; open: ${over().map((box) => flat(box.innerText).slice(0, 40)).join(' / ') || 'nothing'}`
          continue
        }
        // (Grey for a moment after the selection came back.)
        if (off(element)) {
          why = 'it stays grey'
          continue
        }
        element.scrollIntoView({ block: 'nearest', inline: 'nearest' })
        const box = (element.type === 'checkbox' && element.closest('label')?.getClientRects().length ? element : element).getBoundingClientRect()
        const [x, y] = [box.x + box.width / 2, box.y + box.height / 2]
        const top = document.elementFromPoint(x, y)
        if (top && (element.contains(top) || top.contains(element))) return { x, y }
        why = `under ${top?.dataset.testid ?? top?.className ?? 'nothing'}`
      }
      return { why }
    },
    /** Waits until the page looks as `base`; what differs otherwise. */
    async back(ms) {
      for (const end = performance.now() + ms; ; await next()) {
        const now = look()
        if (same(now, this.base)) return null
        if (performance.now() > end) {
          if (now.words === this.base.words) return 'the grid is drawn differently'
          const at = [...now.words].findIndex((letter, index) => letter !== this.base.words[index])
          return `"${now.words.slice(Math.max(0, at - 20), at + 20)}" was "${this.base.words.slice(Math.max(0, at - 20), at + 20)}"`.replace(/\s+/g, ' ')
        }
      }
    },
    /** Undoes what the press did, a step at a time. */
    async undo() {
      if (document.querySelector('[data-testid=kit-zoom]').value !== '100%') document.querySelector('[data-testid=sheet-view-zoom-100]')?.click()
      const button = () => document.querySelector('[data-testid=sheet-undo]')
      for (const end = performance.now() + 1500; !button().disabled && performance.now() < end; await next()) {
        const before = look()
        button().click()
        // The button greys a moment after the grid is drawn.
        for (const soon = performance.now() + 400; same(before, look()) && !button().disabled && performance.now() < soon; ) await next()
        for (const soon = performance.now() + 80; !button().disabled && performance.now() < soon; ) await next()
      }
    },
    /** Keeps how the page looks at rest. */
    async rest(kept) {
      let before = look()
      for (let still = 0; still < 8; ) {
        await next()
        const now = look()
        still = same(before, now) ? still + 1 : 0
        before = now
      }
      this[kept] = before
    },
    /** Waits for what a press shows, up to `ms`, and until it has all come: what differs from how it looked at `rest`. */
    async answer(ms, rest = 'base') {
      const shows = (now) => !same(now, this[rest])
      let now = look()
      for (const end = performance.now() + ms; !shows(now) && performance.now() < end; now = look()) await next()
      if (shows(now)) {
        let before = words()
        for (let still = 0, end = performance.now() + 2000; still < 6 && performance.now() < end; ) {
          await next()
          const after = words()
          still = before === after ? still + 1 : 0
          before = after
        }
        now = look()
      }
      const lines = (box) => [
        ...box.innerText.split('\n'),
        ...all('option', box).map((option) => option.textContent),
        ...[...box.querySelectorAll('[placeholder], [aria-label], [title]')].flatMap((item) => ['placeholder', 'aria-label', 'title'].map((key) => item.getAttribute(key))),
      ]
      return {
        shows: shows(now),
        refused: all('.kui-toast[data-level=error]').map((toast) => flat(toast.innerText)),
        notices: all('.kui-toast').map((toast) => flat(toast.innerText)),
        menus: over().filter((box) => !/dialog/.test(box.getAttribute('role') ?? '')).length,
        windows: all('[role=dialog], [role=alertdialog]').length,
        lines: [...new Set(over().flatMap(lines).filter(Boolean).map(flat))],
      }
    },
    clear() {
      for (const close of document.querySelectorAll('.kui-toast-close')) close.click()
      return over().length
    },
  }
}

const PALETTE = [/^sheet-font-item-/, /^sheet-size-item-/, /^sheet-table-color-/, /^sheet-table(-design)?-TableStyle/, /^sheet-symbol-item$/, /^sheet-focus-colors-/]

/** Presses each control of `tab` and answers what is wrong with them. */
async function pressAll(e, tab, place, only) {
  const inPage = (fn, ...given) => e.frame().evaluate(fn, ...given)
  const frame = await e.page.locator('#kit').boundingBox()
  const click = async ({ x, y }) => e.page.mouse.click(frame.x + x, frame.y + y)
  const spots = []
  for (const cell of PLACES[place]) spots.push(await e.cellPoint(cell))
  /** Selects the cell, or the objects, by clicks. */
  const choose = async () => {
    for (const [index, { x, y }] of spots.entries()) {
      if (index) await e.page.keyboard.down('Shift')
      await e.page.mouse.click(x, y)
      if (index) await e.page.keyboard.up('Shift')
    }
  }
  let title = ''
  const start = async () => {
    await choose()
    const shown = e.kit.getByTestId(`ribbon-tab-${tab}`)
    await shown.waitFor()
    title = (await shown.innerText()).trim()
    if (tab !== 'File' && (await shown.getAttribute('aria-selected')) !== 'true') await shown.click()
  }
  const away = await e.cellPoint(AWAY)
  /** Keeps how the page looks at rest, with another cell selected too (the frame round the selection covers its borders). */
  const ready = async () => {
    await inPage(CENSUS)
    await e.page.mouse.click(away.x, away.y)
    await inPage(() => window.census.rest('away'))
    await start()
    await inPage(() => window.census.rest('base'))
  }
  await start()
  await ready()
  const wrong = []
  const paths = new Set()
  const tally = { pressed: 0, grey: 0, silent: 0, refused: 0 }
  const reopened = []

  /** The workbook and the editor as before the press. */
  const restore = async (path) => {
    for (let index = 0; index < 4 && (await inPage(() => window.census.clear())); index += 1) await e.page.keyboard.press('Escape')
    await e.page.keyboard.press('Escape')
    await choose()
    await inPage(() => window.census.undo())
    await start()
    const why = await inPage((ms) => window.census.back(ms), 800)
    if (!why) return
    reopened.push(`${path} (${why})`)
    await reopen(e)
    await ready()
  }
  /** Opens the tab, then each menu of `trail`, and presses `control` there. */
  const press = async (trail, control) => {
    if (tab === 'File') await e.kit.getByTestId('ribbon-tab-File').click()
    for (const [index, item] of [...trail, control].entries()) {
      const where = tab === 'File' ? index : index === 0 ? 'ribbon' : index - 1
      const point = await inPage(([at, wanted]) => window.census.at(at, wanted), [where, item])
      assert(!point.why, `${item.name} cannot be pressed: ${point.why}`)
      if (item.kind === 'select') {
        const list = e.kit.getByTestId(item.id)
        await list.selectOption({ index: 2 })
      } else await click(point)
    }
  }
  /** Presses it and answers what shows within `ms`, or once another cell is selected (the tools that wait for the grid). */
  const see = async (trail, control, ms) => {
    await press(trail, control)
    const found = await inPage((most) => window.census.answer(most), ms)
    if (found.shows) return found
    await e.page.mouse.click(away.x, away.y)
    return inPage(() => window.census.answer(300, 'away'))
  }
  const numbered = (list) => list.map((item, index) => ({ ...item, nth: list.slice(0, index).filter((other) => other.id === item.id && other.name === item.name).length }))
  const walk = async (list, trail) => {
    const tiles = new Set()
    for (const control of numbered(list)) {
      const path = [title, ...trail.map((item) => item.name), control.name || control.id].join(' › ')
      if (trail.length) {
        const palette = /^#[0-9A-F]{6}$/i.test(control.name) ? 'colour' : PALETTE.find((one) => one.test(control.id))
        if (palette && tiles.has(String(palette))) continue
        if (palette) tiles.add(String(palette))
        else if (english(control.name)) wrong.push(`${path}: the name is not in Chinese`)
      } else if (!control.name || english(control.name)) wrong.push(`${path}: the name is not in Chinese`)
      paths.add(path)
      if (control.off) {
        tally.grey += 1
        continue
      }
      let found
      try {
        // On a busy machine a menu can be gone before its row is pressed: opened once more.
        found = await see(trail, control, 600).catch(async () => {
          await restore(path)
          return see(trail, control, 600)
        })
        // A slow one is waited for before it is called silent.
        if (!found.shows && !EXEMPT[path]) {
          await restore(path)
          found = await see(trail, control, 3000)
        }
        if (found.shows && found.menus && !found.windows && trail.length && !control.opens) found = await inPage((ms) => window.census.answer(ms), 300)
      } catch (error) {
        wrong.push(`${path}: ${error.message.split('\n')[0]}`)
        await restore(path)
        continue
      }
      tally.pressed += 1
      for (const text of found.refused) {
        if (EXPECTED[path]?.test(text) && !english(text)) tally.refused += 1
        else wrong.push(`${path}: refused, "${text}"`)
      }
      const foreign = [...found.notices.filter((text) => !found.refused.includes(text) && english(text)), ...found.lines
        // A function's name, a character's in Unicode, and a Chinese line that names a font or a standard.
        .filter((text) => !/^[A-Z][A-Z0-9 .-]*(\(.*)?$/.test(text) && !han.test(text) && english(text))]
      if (foreign.length) wrong.push(`${path}: in English, "${foreign.slice(0, 4).join('", "')}"`)
      if (!found.shows) {
        if (EXEMPT[path]) tally.silent += 1
        else wrong.push(`${path}: nothing to see`)
      }
      const opened = found.menus && !found.windows ? await inPage((at) => window.census.controls(at), tab === 'File' ? trail.length + 1 : trail.length) : []
      await restore(path)
      if (opened.length && trail.length < 2) await walk(opened, [...trail, control])
    }
  }
  if (tab === 'File') {
    await e.kit.getByTestId('ribbon-tab-File').click()
    await e.until(async () => (await inPage(() => window.census.controls(0).length)) > 0)
    const rows = await inPage(() => window.census.controls(0))
    await restore('File')
    await walk(rows, [])
  } else {
    assert.equal(await e.kit.locator('[data-testid^=kui-ribbon-collapsed-]:visible').count(), 0, 'the window is wide enough for every group')
    await walk((await inPage(() => window.census.controls('ribbon'))).filter(({ id }) => !only || only.test(id)), [])
  }
  // The two lists name buttons there are.
  if (!only) for (const path of [...Object.keys(EXPECTED), ...Object.keys(EXEMPT)]) if (path.startsWith(`${title} › `) && !paths.has(path)) wrong.push(`${path}: no such button`)
  console.log(`  ${title}: ${tally.pressed} pressed, ${tally.grey} grey, ${tally.refused} rightly refused, ${tally.silent} rightly silent, ${wrong.length} wrong${reopened.length ? `; opened again after ${reopened.join(', ')}` : ''}`)
  return wrong
}

/** The workbook: the sample (numbers, a chart), and under them a table and a shape. */
async function reopen(e) {
  await e.page.reload()
  await e.page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90_000 })
  await e.until(() => e.kit.getByTestId('sheet-strip').isVisible())
  await setUp(e)
}
async function setUp(e) {
  // What the page's host gives when a file is asked for.
  await e.page.evaluate(async () => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 60, height: 40 })
    canvas.getContext('2d').fillRect(0, 0, 60, 40)
    const picture = await new Promise((done) => canvas.toBlob(done, 'image/png'))
    window.devHost.files.set('Logo.png', { bytes: await picture.arrayBuffer(), version: 1 })
    window.devHost.files.set('Visits.csv', { bytes: new TextEncoder().encode('Day,Visits\n1,20\n2,24\n').buffer, version: 1 })
    window.devHost.scriptHostPick(...Array(8).fill(({ accept }) => (accept.includes('csv') ? 'Visits.csv' : 'Logo.png')))
  })
  await e.agent([
    // The sample's colour scale would cover a fill.
    { command: 'conditionalFormat.clearRules', params: { range: 'A1:H6' } },
    // The cell has something to take away: a fill and an indent.
    { command: 'format.set', params: { range: 'B3', style: { fill: { color: { rgb: '#DDEBF7' } }, align: { horizontal: 'right', indentLevel: 1 } } } },
    { command: 'range.setValues', params: { range: 'D10', values: [['Item', 'Count'], ['North', 4], ['South', 6], ['West', 5]] } },
    { command: 'table.insert', params: { range: 'D10:E13' } },
    // The shape pressed for is between two others, over the one and under the other.
    { command: 'shape.insert', params: { kind: 'ellipse', at: 'A8', width: 100, height: 50 } },
    { command: 'shape.insert', params: { kind: 'rectangle', at: 'A11', width: 120, height: 60, text: 'Note' } },
    { command: 'shape.insert', params: { kind: 'ellipse', at: 'B13', width: 90, height: 50 } },
  ])
  await e.until(async () => (await e.details()).workbook.sheets[0].drawings.length === 4)
}

const list = TABS.map(([tab, place, only]) => [
  only ? place : tab,
  async (e) => {
    const wrong = await pressAll(e, tab, place, only)
    for (const line of wrong) console.log(`    wrong: ${line}`)
    assert.equal(wrong.length, 0, `${wrong.length} of its buttons`)
  },
])

/** All the tabs, those of each row in one browser. */
const HALVES = [
  ['home', 'File', 'formulas', 'data', 'tableDesign', 'chartDesign'],
  ['insert', 'draw', 'pageLayout', 'objects', 'review', 'view', 'shapeFormat'],
]
const [, , which = 'chromium', ...tabs] = process.argv
if (tabs.length) {
  await segments('census', list, async () => {
    const e = await open({ which, query: 'locale=zh-CN', width: 2400, height: 900 })
    await setUp(e)
    return e
  })
} else {
  assert.deepEqual(HALVES.flat().sort(), list.map(([name]) => name).sort(), 'every tab is in one of the two')
  const ends = HALVES.map((names) => new Promise((done) => spawn(process.execPath, [fileURLToPath(import.meta.url), which, ...names], { stdio: 'inherit' }).on('exit', done)))
  process.exitCode = (await Promise.all(ends)).every((code) => code === 0) ? 0 : 1
}
