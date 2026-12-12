// The person's view of a workbook kept by the host (`?view-state=1`, Kit UI protocol section 7n,
// kit-data sheet.md Q9): node tests/view-state.mjs [chromium|webkit]. The person shows a second
// sheet, moves to a cell and scrolls; a second after the view rests the host keeps
// `{ v: 1, page, camera, active }` (never in the file, which stays saved). Opened again, the
// workbook shows that sheet with that cell, the grid where it was. A person who may only read
// keeps a view too. Needs the engine and fonts built into public/ (pnpm run engine). Run it with
// no HTTP proxy set.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1280, height: 800 } })
context.setDefaultTimeout(10000)
// The editor's autosave off: this test saves with the Save button, which shows only while unsaved.
await context.addInitScript(() => window.localStorage.setItem('kit.sheet.autosave', 'off'))
const page = await context.newPage()
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 100) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const kit = page.frameLocator('#kit')
const ai = (steps) => page.evaluate(async (steps) => window.devHost.connection().ai.run(steps, false), steps)
const details = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details
/** The view state the host keeps for the open workbook. */
const kept = () =>
  page.evaluate(() => {
    const path = [...window.devHost.files.keys()].find((name) => /\.(xlsx|ksheet)$/.test(name))
    return window.devHost.history.viewState(path)?.state ?? null
  })
const opened = () => page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
const grid = () => kit.getByTestId('sheet-canvas-region')
const scroll = async (dy) => {
  const box = await grid().boundingBox()
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.wheel(0, dy)
}

try {
  await page.goto(`${origin}/dev.html?view-state=1`)
  await opened()
  step('the workbook opens', await until(async () => (await details())?.sheet != null))
  const first = (await details()).sheet
  // A second sheet, saved; the person shows it.
  await ai([{ command: 'sheet.insert', params: { name: 'Second' } }])
  await kit.getByTestId('sheet-save').click()
  step('the new sheet is saved', await until(async () => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false)))
  await kit.getByTestId('sheet-tab-Second').click()
  step('the person shows the second sheet', await until(async () => (await details()).sheet === 'Second'))
  // Moves to D6 with the keyboard and scrolls the grid down.
  await grid().click({ position: { x: 60, y: 30 } })
  await until(async () => (await details()).active === 'A1')
  for (let i = 0; i < 5; i += 1) await page.keyboard.press('ArrowDown')
  for (let i = 0; i < 3; i += 1) await page.keyboard.press('ArrowRight')
  step('the person moves to D6', await until(async () => (await details()).active === 'D6'), (await details()).active)
  await scroll(600)
  step(
    'the host keeps the sheet, the cell and the camera once the view rests',
    await until(async () => {
      const state = await kept()
      return state?.v === 1 && typeof state.page === 'string' && state.page.startsWith('sheet:') && state.active === 'D6' && state.camera?.y > 0
    }, 60),
    JSON.stringify(await kept()),
  )
  const camera = (await kept())?.camera
  const sheetPage = (await kept())?.page
  step('the file is not changed by the view', await until(async () => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false)))

  // Opened again: the sheet, the cell and the camera come back.
  await page.evaluate(() => {
    document.getElementById('status').textContent = ''
    return window.devHost.reload()
  })
  await opened()
  step('the workbook opens again on the sheet the person showed', await until(async () => (await details())?.sheet === 'Second'), (await details())?.sheet)
  step('at the cell they left', await until(async () => (await details()).active === 'D6'), (await details()).active)
  await page.waitForTimeout(1500)
  {
    const state = await kept()
    const near = (a, b) => Math.abs(a - b) <= 1
    step('with the grid where it was', state?.page === sheetPage && near(state?.camera?.x, camera.x) && near(state?.camera?.y, camera.y) && near(state?.camera?.zoom, camera.zoom), JSON.stringify({ state, camera }))
  }

  // Back on the first sheet: kept at once.
  await kit.getByTestId(`sheet-tab-${first}`).click()
  step('another sheet shown is kept', await until(async () => (await kept())?.page !== sheetPage, 50), JSON.stringify(await kept()))

  // A person who may only read keeps a view too.
  await page.goto(`${origin}/dev.html?view-state=1&role=viewer`)
  await opened()
  step('a viewer opens the workbook', await until(async () => (await details())?.sheet != null))
  await scroll(400)
  step('the viewer\'s view is kept', await until(async () => (await kept())?.camera?.y > 0, 60), JSON.stringify(await kept()))
} catch (error) {
  step('ran to the end', false, error instanceof Error ? error.stack : String(error))
}

step('no page errors', errors.length === 0, errors.join(' | '))
await browser.close()
await server.close()
console.log(failures ? `${which}: ${failures} failed` : `${which}: all passed`)
process.exit(failures ? 1 : 0)
