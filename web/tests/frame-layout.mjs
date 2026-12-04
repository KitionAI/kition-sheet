// The editor's rows stack without overlapping, and the sheet tabs open their menu without an
// arrow, through the development host: node tests/frame-layout.mjs [chromium|webkit]
// In each display mode, at 1000 and 1300 px, in Chinese and English: the ribbon's group labels end
// above the formula bar, the formula bar (and the Name Box and field in it) ends above the grid,
// and what the page draws at a group label and at a column letter is that label and the grid. The
// active sheet tab has no menu arrow; a right-click on a tab, and Shift+F10 or the menu key on the
// focused tab, open the sheet menu with all its rows. Prints PASS or FAIL per step. Run it with no
// HTTP proxy set: the dev server is on loopback.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] === 'webkit' ? 'webkit' : 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}

/** Opens the sample at `width` px in `locale` and `mode`; answers the page and the kit's frame. */
async function open(width, locale, mode) {
  const context = await browser.newContext({ viewport: { width, height: 800 } })
  const page = await context.newPage()
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(`${origin}/dev.html?locale=${locale}&modes=${mode}`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  const kit = await (await page.waitForSelector('#kit')).contentFrame()
  await kit.getByTestId('sheet-strip').waitFor()
  await kit.getByTestId('sheet-formula-bar').waitFor()
  await page.waitForTimeout(500)
  return { context, page, kit, errors }
}

/** The boxes of the ribbon's group labels, the formula bar and what is in it, and the grid. */
const boxes = (kit) =>
  kit.evaluate(() => {
    const box = (element) => {
      const r = element.getBoundingClientRect()
      return { top: r.top, bottom: r.bottom, left: r.left, right: r.right, width: r.width, height: r.height }
    }
    const shown = (element) => element.getClientRects().length > 0 && getComputedStyle(element).visibility !== 'hidden'
    const labels = [...document.querySelectorAll('.kui-ribbon-group-label')].filter(shown)
    const bar = document.querySelector('[data-testid="sheet-formula-bar"]')
    const parts = [...bar.querySelectorAll('[data-testid="sheet-name-box"], [data-testid="sheet-formula"], button')].filter(shown)
    const grid = document.querySelector('[data-testid="sheet-canvas-region"]')
    // The frame's rows above its body (the top bar, the menus, Classic's ribbon).
    const body = document.querySelector('.kui-frame-body')
    const above = [...body.parentElement.children].slice(0, [...body.parentElement.children].indexOf(body)).filter(shown)
    // What the page draws at the middle of each label, and at the middle of column B's letter.
    const hit = (x, y) => document.elementFromPoint(x, y)
    const gridBox = box(grid)
    const header = hit(gridBox.left + 46 + 64 + 32, gridBox.top + 10)
    return {
      labels: labels.map((label) => ({ ...box(label), text: label.textContent, drawn: label.contains(hit(box(label).left + box(label).width / 2, box(label).top + box(label).height / 2)) })),
      above: above.map((row) => ({ ...box(row), cls: String(row.className) })),
      bar: box(bar),
      parts: parts.map((part) => ({ ...box(part), id: part.getAttribute('data-testid') ?? part.getAttribute('aria-label') })),
      grid: gridBox,
      headerDrawn: grid.contains(header),
      headerAt: header ? `${header.tagName}.${header.className}` : 'nothing',
    }
  })

try {
  for (const mode of ['menus', 'classic']) {
    for (const width of [1000, 1300]) {
      for (const locale of ['zh-CN', 'en-US']) {
        const at = `${mode} ${width}px ${locale}`
        const { context, page, kit, errors } = await open(width, locale, mode)
        try {
          const b = await boxes(kit)
          const lowest = Math.max(...b.labels.map((label) => label.bottom))
          if (mode === 'classic') step(`${at}: the ribbon shows its group labels`, b.labels.length > 0, `${b.labels.length}`)
          step(`${at}: every group label ends above the formula bar`, b.labels.every((label) => label.bottom <= b.bar.top + 0.5), `labels end ${lowest}, bar starts ${b.bar.top}`)
          const over = b.above.filter((row) => row.bottom > b.bar.top + 0.5)
          step(`${at}: the frame's rows above the body end above the formula bar`, b.above.length > 0 && over.length === 0, JSON.stringify(over))
          step(`${at}: every group label is drawn uncovered`, b.labels.every((label) => label.drawn), JSON.stringify(b.labels.filter((label) => !label.drawn).map((label) => label.text)))
          step(`${at}: the formula bar ends above the grid`, b.bar.bottom <= b.grid.top + 0.5, `bar ends ${b.bar.bottom}, grid starts ${b.grid.top}`)
          const outside = b.parts.filter((part) => part.top < b.bar.top - 0.5 || part.bottom > b.bar.bottom + 0.5)
          step(`${at}: the Name Box, the field and the bar's buttons stay inside the bar`, b.parts.length >= 2 && outside.length === 0, JSON.stringify(outside))
          step(`${at}: the column letters are drawn uncovered`, b.headerDrawn, b.headerAt)
          if (mode === 'menus' && width === 1000) await page.screenshot({ path: `test-results/frame-layout-${which}-${mode}-${width}-${locale}.png` })
          step(`${at}: no page errors`, errors.length === 0, errors.join(' | '))
        } finally {
          await context.close()
        }
      }
    }
  }

  // The sheet tabs: no arrow, the menu on a right-click and on the keyboard.
  const { context, page, kit, errors } = await open(1000, 'en-US', 'menus')
  try {
    const strip = kit.getByTestId('sheet-strip')
    const active = strip.locator('[role="tab"][aria-selected="true"]')
    const name = (await active.getAttribute('data-testid')).slice('sheet-tab-'.length)
    const item = active.locator('xpath=..')
    step('the active tab has no menu arrow', (await kit.getByTestId('sheet-menu-arrow').count()) === 0 && (await item.locator('button:not([role="tab"])').count()) === 0, `${await item.locator('button:not([role="tab"])').count()} buttons in the tab`)
    const rows = ['sheet-menu-insert', 'sheet-menu-rename', 'sheet-menu-move', 'sheet-menu-copy', 'sheet-menu-color', 'sheet-menu-hide', 'sheet-menu-delete']
    const menuRows = async () => {
      const found = []
      for (const row of rows) if ((await kit.getByTestId('sheet-menu').getByTestId(row).count()) > 0) found.push(row)
      return found
    }
    await active.click({ button: 'right' })
    await kit.getByTestId('sheet-menu').waitFor({ timeout: 5000 }).catch(() => undefined)
    const byMouse = await menuRows()
    step('a right-click on the tab opens the sheet menu with every row', byMouse.length === rows.length, JSON.stringify(byMouse))
    await page.keyboard.press('Escape')
    await kit.getByTestId('sheet-menu').waitFor({ state: 'detached', timeout: 5000 }).catch(() => undefined)
    step('Escape closes the sheet menu', (await kit.getByTestId('sheet-menu').count()) === 0)

    await kit.getByTestId(`sheet-tab-${name}`).focus()
    await page.keyboard.press('Shift+F10')
    await kit.getByTestId('sheet-menu').waitFor({ timeout: 5000 }).catch(() => undefined)
    const byShiftF10 = await menuRows()
    step('Shift+F10 on the focused tab opens the sheet menu', byShiftF10.length === rows.length, JSON.stringify(byShiftF10))
    await page.keyboard.press('Escape')
    await kit.getByTestId('sheet-menu').waitFor({ state: 'detached', timeout: 5000 }).catch(() => undefined)

    await kit.getByTestId(`sheet-tab-${name}`).focus()
    await page.keyboard.press('ContextMenu')
    await kit.getByTestId('sheet-menu').waitFor({ timeout: 5000 }).catch(() => undefined)
    step('the menu key on the focused tab opens the sheet menu', (await menuRows()).length === rows.length)
    await page.keyboard.press('Escape')
    await page.screenshot({ path: `test-results/frame-layout-${which}-tabs.png` })
    step('tabs: no page errors', errors.length === 0, errors.join(' | '))
  } finally {
    await context.close()
  }
} finally {
  await browser.close()
  await server.close()
}
console.log(`${which}: ${failures ? `${failures} failed` : 'all passed'}`)
process.exit(failures ? 1 : 0)
