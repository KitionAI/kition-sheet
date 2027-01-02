// The button census: every button and menu row of every ribbon tab, those that come with a table, a pivot table, an object
// or a chart too, pressed once in the Chinese editor, each from the same state: a cell with a number (or the object)
// selected, the workbook as it opened. A press fails, named, when
// - it is refused, unless EXPECTED says so with the words the person reads (never "missing parameter");
// - what it shows has English words of the editor or the engine in it, or its own name has;
// - nothing changes that a person sees (the grid as drawn, the ribbon and the bars, a menu, a window, a notice),
//   unless EXEMPT has the reason it is rightly silent;
// - it opens a window whose OK, pressed as the window opened, changes the workbook as it is saved, unless ACTS says what
//   that OK does by itself, or leaves a step to undo that changes nothing.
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
  '开始 › 清除 › 清除超链接': 'the cell has no link',
  '绘图 › 选择': 'it is the tool in hand (the button is pressed)',
  '绘图 › 套索选择': 'it waits for a drag over ink, and selecting is the tool in hand',
  '页面布局 › 上移一层': 'the two objects are in front of the others',
  '视图 › 网格线颜色 › 自动': 'the lines have no colour of their own',
  '视图 › 高亮颜色 › 高亮颜色 1': 'the colour is in use already, and the highlight is off',
  '视图 › 缩放 › 100%': 'this is the zoom',
  '视图 › 缩放 › 确定': 'the zoom in the field is the one there is',
  '视图 › 100%': 'this is the zoom',
  '公式 › 立即计算': 'every result is as calculated already',
  '公式 › 计算工作表': 'every result is as calculated already',
  '图表设计 › 更改图表类型 › 簇状柱形图': 'the chart is of this type',
  '图表设计 › 图例 › 底部': 'the legend is at the bottom',
  '图表设计 › 趋势线 › 无': 'the chart has no trendline',
  '图表设计 › 误差线 › 无': 'the chart has no error bars',
  '数据透视表 › 刷新': 'the table is as its data is',
  '数据透视表设计 › 分类汇总 › 在组的顶部显示': 'the subtotals are there',
  '数据透视表设计 › 总计 › 对行和列启用': 'the table has both',
  '数据透视表设计 › 总计 › 仅对列启用': 'no field is in the columns, so the rows have no totals to lose',
  '数据透视表设计 › 报表布局 › 以压缩形式显示': 'the rows are laid out so',
  '形状格式 › 形状效果 › 无阴影': 'the shape has no shadow',
  '形状格式 › 形状效果 › 无发光': 'the shape has no glow',
  '形状格式 › 转换 › 无转换': 'the text has its own shape',
  '形状格式 › 更改形状 › 矩形': 'the shape is a rectangle',
  '形状格式 › 形状轮廓 › 0.75 磅': 'the outline is this wide',
  '形状格式 › 形状轮廓 › 0.5 磅': 'on this screen it is a pixel wide, as before',
}
/** Windows whose OK does something as they open, and what. */
const ACTS = {
  '开始 › 排序选项 › 自定义排序': 'it sorts by the first column, as the window says',
  '开始 › 套用表格样式 › 表样式浅色 2': 'it makes a table of the cells it names',
  '插入 › 数据透视表': 'it makes a pivot table of the cells it names, on a new sheet',
  '页面布局 › 设置打印区域': 'it prints the selection alone',
  '页面布局 › 分页符': 'it puts a break before the cell',
  '页面布局 › 对齐': 'it aligns the two objects to the left',
  '图表设计 › 更改颜色': 'it gives the chart the colours of the first palette, as the window says',
  '图表设计 › 更改图表类型 › 饼图': 'the window asks which series the pie shows, and OK takes the first',
  '图表设计 › 更改图表类型 › 圆环图': 'the window asks which series the doughnut shows, and OK takes the first',
  '数据 › 排序': 'it sorts by the first column, as the window says',
  '数据 › 分列': 'it splits the cell at its commas (there are none), and that is a step to undo',
}
/** Presses the ribbon remembers (a colour used last): the page is at rest with them. */
const REMEMBERED = /更多选项 › #[0-9A-F]{6}$/
/** Words that are the same in Chinese, and those of the census's workbook. */
const SAME = /\b(Kition|Excel|XLSX|XLTX|CSV|PDF|HTML|PNG|Web|XML|URL|Calibri|Cambria|Arial|Aptos|Times New Roman|Courier New|Verdana|Georgia|Helvetica|Tahoma|Consolas|Cmd|Ctrl|Shift|Alt|Delete|https?)\b|\.(pdf|csv|html|png|xlsx|xltx)\b|[⌘⌃⌥⇧]\+?[A-Z]?/g
const OWN = /#[0-9A-F]{6}\b|Sample( \d)?\.(xlsx|ksheet)|\b(Region|Total|North|South|East|West|Sheet\d|Sample|Sales by quarter|Table\d|Item|Count|Sum of Count|Visits|Logo)\b/g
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
  ['pivotAnalyze', 'pivot'],
  ['pivotDesign', 'pivot'],
  // Page Layout arranges the objects selected.
  ['pageLayout', 'objects', /^sheet-cmd-arrange\./],
]
const PLACES = { cell: ['B3'], table: ['E12'], shape: ['A12'], chart: ['J9'], pivot: ['N12'], objects: ['A12', 'B15'] }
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
  // (A menu's submenu is inside it, and one more.)
  const submenu = (element) => element.closest('.kui-submenu-popover')
  const over = () => all(OVER).filter((box, _index, boxes) => !boxes.some((other) => other !== box && other.contains(box) && submenu(other) === submenu(box)))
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
  /** Whether the page looks as `kept` (its words first: reading the pixels back is slow in WebKit). */
  const as = (kept) => words() === kept.words && drawn() === kept.drawn
  const next = () => new Promise((done) => setTimeout(done, 16))
  const RIBBON = '.kui-ribbon-body .kui-ribbon-group'
  const controls = (place) => {
    if (place === 'ribbon') return all(`${RIBBON} button, ${RIBBON} input[type=checkbox], ${RIBBON} select`)
    const box = over()[place]
    return box ? all('button, [role^=menuitem], [role=option]', box).filter((element) => submenu(element) === submenu(box)) : []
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
      toggles: element.type === 'checkbox' || element.hasAttribute('aria-pressed'),
    })),
    /** The controls of a menu, once they are there: some wait for the engine. */
    async rows(place) {
      for (const end = performance.now() + 2000; !controls(place).length && performance.now() < end; ) await next()
      return this.controls(place)
    },
    /** Where to press the control, once it is there and nothing is over it; else `why` it cannot be pressed. */
    async at(place, wanted) {
      let why = ''
      for (const end = performance.now() + 3000; performance.now() < end; await next()) {
        const element = controls(place).filter((item) => (item.dataset.testid ?? '') === wanted.id && name(item) === wanted.name)[wanted.nth]
        if (!element) {
          why = `not among ${controls(place).length} there; open: ${over().map((box) => flat(box.innerText).slice(0, 40) || 'an empty one').join(' / ') || 'nothing'}`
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
    /** Waits until the page no longer looks as `base`: the objects are let go of. */
    async left() {
      for (const end = performance.now() + 1000; words() === this.base.words && performance.now() < end; ) await next()
    },
    /** Waits until the page looks as `base`; what differs otherwise. */
    async back(ms) {
      for (const end = performance.now() + ms; ; await next()) {
        if (as(this.base)) return null
        if (performance.now() > end) {
          const now = look()
          if (now.words === this.base.words) return 'the grid is drawn differently'
          const at = [...now.words].findIndex((letter, index) => letter !== this.base.words[index])
          return `"${now.words.slice(Math.max(0, at - 20), at + 20)}" was "${this.base.words.slice(Math.max(0, at - 20), at + 20)}"`.replace(/\s+/g, ' ')
        }
      }
    },
    /** The zoom and the comments beside the sheet are no steps to undo; whether it was zoomed. */
    async shut() {
      const zoomed = () => document.querySelector('[data-testid=kit-zoom]').value !== '100%'
      const was = zoomed()
      if (was) document.querySelector('[data-testid=sheet-view-zoom-100]')?.click()
      if (document.querySelector('[data-testid=sheet-comments-panel]')) document.querySelector('[data-testid="sheet-cmd-view.comments"]')?.click()
      for (const end = performance.now() + 1000; zoomed() && performance.now() < end; ) await next()
      return was
    },
    /** Keeps how the page looks at rest. */
    async rest(kept) {
      let before = look()
      for (let still = 0; still < 8; ) {
        await next()
        still = as(before) ? still + 1 : 0
        if (!still) before = look()
      }
      this[kept] = before
    },
    /** Waits for what a press shows, up to `ms`, and until it has all come: what differs from how it looked at `rest`. */
    async answer(ms, rest = 'base') {
      const shows = () => !as(this[rest])
      let shown = shows()
      for (const end = performance.now() + ms; !shown && performance.now() < end; shown = shows()) await next()
      if (shown) {
        let before = words()
        for (let still = 0, end = performance.now() + 2000; still < 6 && performance.now() < end; ) {
          await next()
          const after = words()
          still = before === after ? still + 1 : 0
          before = after
        }
        shown = shows()
      }
      const lines = (box) => [
        ...box.innerText.split('\n'),
        ...all('option', box).map((option) => option.textContent),
        ...[...box.querySelectorAll('[placeholder], [aria-label], [title]')].flatMap((item) => ['placeholder', 'aria-label', 'title'].map((key) => item.getAttribute(key))),
      ]
      return {
        shows: shown,
        refused: all('.kui-toast[data-level=error]').map((toast) => flat(toast.innerText)),
        notices: all('.kui-toast').map((toast) => flat(toast.innerText)),
        menus: over().filter((box) => !/dialog/.test(box.getAttribute('role') ?? '')).length,
        windows: all('[role=dialog], [role=alertdialog]').length,
        lines: [...new Set(over().flatMap(lines).filter(Boolean).map(flat))],
      }
    },
    /** Where the OK of the window in front is; null for one without (a list, a notice). */
    ok() {
      const open = all('[role=dialog], [role=alertdialog]').at(-1)
      const button = open && all('[data-testid$="-ok"]', open)[0]
      this.front = open
      if (!button || off(button)) return null
      button.scrollIntoView({ block: 'nearest' })
      const box = button.getBoundingClientRect()
      return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
    },
    /** Waits until the window in front is done: gone, in another's place, or saying why not. */
    async done(ms) {
      const front = () => all('[role=dialog], [role=alertdialog]').at(-1)
      const was = this.front
      for (const end = performance.now() + ms; front() === was && !flat(was.querySelector('[role=alert]')?.innerText) && !all('.kui-toast').length && performance.now() < end; ) await next()
      return all('.kui-toast[data-level=error]').map((toast) => flat(toast.innerText))
    },
    clear() {
      for (const close of document.querySelectorAll('.kui-toast-close')) close.click()
      return over().length
    },
  }
}

const PALETTE = [/^sheet-font-item-/, /^sheet-size-item-/, /^sheet-table-color-/, /^sheet-table(-design)?-TableStyle/, /^sheet-pivot-style-/, /^sheet-symbol-item$/, /^sheet-focus-colors-/]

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
  /** The windows without an OK (a list to work on, a notice, an export), and what had to be done twice. */
  const lists = []
  const reopened = []
  let title = ''
  const start = async () => {
    await choose()
    const shown = e.kit.getByTestId(`ribbon-tab-${tab}`)
    // (On a very busy machine the object is chosen once more; the summary says so.)
    await shown.waitFor({ timeout: 5000 }).catch(async () => {
      reopened.push('an object was chosen twice')
      await choose()
      await shown.waitFor()
    }).catch(async () => {
      const { active, selection, chart, shape, editing } = await e.details()
      throw new Error(`the tab ${tab} does not come; selected: ${JSON.stringify({ active, selection, chart, shape, editing })}; open: ${await inPage(() => window.census.clear())}`)
    })
    title = (await shown.innerText()).trim()
    if (tab !== 'File' && (await shown.getAttribute('aria-selected')) !== 'true') await shown.click()
  }
  const away = await e.cellPoint(AWAY)
  /** The workbook as it is saved. */
  const saved = async () => (await e.ask('file.saveBytes', { format: 'json' })).base64
  /** The steps that can be undone. */
  const steps = async () => (await e.ask('history.list')).undo.length
  /** As many as there are at rest, and the workbook as it is saved then. */
  let atRest = 0
  let kept = ''
  /** Keeps how the page looks at rest, with another cell selected too (the frame round the selection covers its borders). */
  const ready = async () => {
    await inPage(CENSUS)
    // (The tab first: what is silent would differ from a look at another tab.)
    await start()
    await e.page.mouse.click(away.x, away.y)
    await inPage(() => window.census.rest('away'))
    await start()
    await inPage(() => window.census.rest('base'))
    atRest = await steps()
    kept = await saved()
  }
  await ready()
  const wrong = []
  const paths = new Set()
  const tally = { pressed: 0, grey: 0, silent: 0, refused: 0, confirmed: 0, acts: 0 }

  /** The workbook and the editor as before the press; `again` presses a button that is its own way back. */
  const restore = async (path, again) => {
    for (let index = 0; index < 4 && (await inPage(() => window.census.clear())); index += 1) await e.page.keyboard.press('Escape')
    await e.page.keyboard.press('Escape')
    if (await inPage(() => window.census.shut())) await e.home()
    for (let more = (await steps()) - atRest; more > 0; more -= 1) await e.ask('edit.undo', { scope: 'person' })
    if (place !== 'cell') {
      await e.page.mouse.click(away.x, away.y)
      // (Chosen again before the page had shown this, they would seem to be back, and their tab go and come under the next press.)
      await inPage(() => window.census.left())
    }
    await start()
    if (REMEMBERED.test(path)) await inPage(() => window.census.rest('base'))
    let why = await inPage((ms) => window.census.back(ms), again ? 200 : 800)
    if (why && again) {
      await again()
      // The grid moves when the formula bar comes back.
      await inPage(() => window.census.rest('moved'))
      await start()
      why = await inPage((ms) => window.census.back(ms), 800)
    }
    if (!why) return
    reopened.push(`the page was opened again after ${path} (${why})`)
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
  /** Presses OK in the window the press opened, as it opened: what it changed is wrong. */
  const confirm = async (path) => {
    const ok = await inPage(() => window.census.ok())
    if (!ok) {
      lists.push(path)
      return
    }
    if (ACTS[path]) {
      tally.acts += 1
      return
    }
    const before = await saved()
    await click(ok)
    const refused = await inPage((ms) => window.census.done(ms), 3000)
    tally.confirmed += 1
    for (const text of refused) if (english(text)) wrong.push(`${path}: its OK is refused in English, "${text}"`)
    const after = await saved()
    if (after !== before) wrong.push(`${path}: its OK changes the workbook, and nothing was changed in the window`)
    else if (after === kept && (await steps()) > atRest) wrong.push(`${path}: a step to undo that changes nothing`)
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
      if (found.windows) await confirm(path)
      const opened = found.menus && !found.windows ? await inPage((at) => window.census.rows(at), tab === 'File' ? trail.length + 1 : trail.length) : []
      if (control.opens && !found.windows && !opened.length) wrong.push(`${path}: its menu has nothing to press`)
      await restore(path, control.toggles && !trail.length ? () => press(trail, control) : undefined)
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
  if (!only) for (const path of [EXPECTED, EXEMPT, ACTS].flatMap(Object.keys)) if (path.startsWith(`${title} › `) && !paths.has(path)) wrong.push(`${path}: no such button`)
  console.log(`  ${title}: ${tally.pressed} pressed, ${tally.grey} grey, ${tally.refused} rightly refused, ${tally.silent} rightly silent, ${tally.confirmed} windows confirmed unchanged, ${tally.acts} whose OK acts, ${wrong.length} wrong${lists.length ? `; without an OK: ${lists.join(', ')}` : ''}${reopened.map((what) => `; ${what}`).join('')}`)
  return wrong
}

/** The workbook: the sample (numbers, a chart), under them a table and a shape, and beside them a pivot table. */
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
    // A pivot table of it, with two fields for the rows: the items, and their counts.
    { command: 'pivot.insert', params: { source: 'D10:E13', destination: 'N9' } },
    ...['Item', 'Count'].map((field) => ({ command: 'pivot.addField', params: { field, area: 'rows' } })),
    { command: 'pivot.addField', params: { field: 'Count', area: 'values' } },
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
  ['home', 'File', 'formulas', 'data', 'tableDesign', 'chartDesign', 'pivotAnalyze', 'pivotDesign'],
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
