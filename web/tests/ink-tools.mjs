// Leaving the Draw tab's pens in a real browser, through the development host:
// node tests/ink-tools.mjs [chromium|webkit]
// Each pen and the eraser is put down again by Select, by clicking it again, by Escape and by
// Lasso Select, in Classic (the ribbon) and in Menus (the Draw menu): the button shows the tool in
// hand, and afterwards a click on the grid selects a cell and a drag draws no ink. A click with a
// pen that does not move leaves no stroke.
import assert from 'node:assert/strict'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
const kit = page.frameLocator('#kit')
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
const run = (command, params = {}) => page.evaluate(async ({ command, params }) => (await window.devHost.connection().ai.run([{ command, params }], false)).completed[0].result, { command, params })
// The person's ink tool is read as the host (`origin: 'system'`): ink.state is the editor's, closed to an agent.
const host = (command, params = {}) => page.evaluate(async ({ command, params }) => (await window.devHost.connection().ai.run([{ command, params }], false, { origin: 'system' })).completed[0].result, { command, params })
const until = async (check, message) => {
  for (let n = 0; n < 50; n += 1) { if (await check().catch(() => false)) return; await page.waitForTimeout(100) }
  assert.fail(message)
}
const inks = async () => (await run('drawing.describe', {})).objects.filter((o) => o.kind === 'ink').length
const HEADER = { x: 46, y: 21 }
// The page point of sheet point (x, y) at 100%, below the workbook's own table and left of its chart.
const at = async (x, y) => {
  const region = await kit.getByTestId('sheet-canvas-region').boundingBox()
  return { x: region.x + HEADER.x + x, y: region.y + HEADER.y + y }
}
const drag = async (from, to) => {
  const a = await at(...from)
  const b = await at(...to)
  await page.mouse.move(a.x, a.y)
  await page.mouse.down()
  await page.mouse.move((a.x + b.x) / 2, (a.y + b.y) / 2, { steps: 3 })
  await page.mouse.move(b.x, b.y, { steps: 3 })
  await page.mouse.up()
}
const clickAt = async (x, y) => {
  const p = await at(x, y)
  await page.mouse.click(p.x, p.y)
}
const selection = () => kit.getByTestId('sheet-status').textContent()

for (const mode of ['classic', 'menus']) {
  try {
    await page.goto(`${origin}/dev.html?modes=${mode}&locale=en-US`)
    await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
    await page.waitForTimeout(500)
    // Classic keeps the Draw tab's ribbon shown; Menus opens the Draw menu for each pick (and it
    // closes when the grid is clicked).
    const draw = async () => {
      if (mode === 'classic') {
        if ((await kit.getByTestId('ribbon-tab-draw').getAttribute('aria-selected')) !== 'true') await kit.getByTestId('ribbon-tab-draw').click()
      } else if (!(await kit.getByTestId('sheet-ink-select').isVisible())) await kit.getByRole('button', { name: 'Draw', exact: true }).first().click()
      await kit.getByTestId('sheet-ink-select').waitFor()
    }
    const pressed = async (tool) => {
      await draw()
      return (await kit.getByTestId(`sheet-ink-${tool}`).getAttribute('aria-pressed')) === 'true'
    }
    const take = async (tool) => {
      await draw()
      await kit.getByTestId(`sheet-ink-${tool}`).click()
      await until(async () => (await host('ink.state')).tool === tool, `${mode}: the ${tool} is in hand`)
      await until(() => pressed(tool), `${mode}: ${tool} shows pressed`)
      if (mode === 'menus') await page.keyboard.press('Escape')
    }
    // Select is in hand: shown so, a click on the grid selects that cell and a drag draws no ink.
    const putDown = async (tool, how) => {
      await until(async () => (await host('ink.state')).tool === 'select', `${mode}: ${how} puts the ${tool} down`)
      await until(async () => !(await pressed(tool)) && (await pressed('select')), `${mode}: after ${how}, Select shows pressed, not ${tool}`)
      if (mode === 'menus') await page.keyboard.press('Escape')
      const before = await inks()
      await drag([150, 330], [260, 360])
      await clickAt(10, 360)
      await until(async () => /· A\d+$/.test((await selection()) ?? ''), `${mode}: after ${how} a click selects a cell (${await selection()})`)
      assert.equal(await inks(), before, `${mode}: after ${how} the ${tool} draws nothing`)
    }

    for (const tool of ['pen', 'pencil', 'highlighter', 'eraser']) {
      await take(tool)
      await draw()
      await kit.getByTestId('sheet-ink-select').click()
      await putDown(tool, 'Select')

      await take(tool)
      await draw()
      await kit.getByTestId(`sheet-ink-${tool}`).click()
      await putDown(tool, `${tool} again`)

      await take(tool)
      await clickAt(10, 400)
      await page.keyboard.press('Escape')
      await putDown(tool, 'Escape')

      await take(tool)
      await draw()
      await kit.getByTestId('sheet-cmd-ink.lasso').or(kit.getByRole('button', { name: 'Lasso Select', exact: true })).first().click()
      await putDown(tool, 'Lasso Select')
    }
    console.log(`PASS ${mode}: Select, the pen again, Escape and Lasso Select put each pen and the eraser down`)

    await take('pen')
    const before = await inks()
    await clickAt(300, 420)
    await clickAt(320, 440)
    await drag([300, 460], [400, 470])
    await until(async () => (await inks()) === before + 1, `${mode}: only the drag draws a stroke`)
    await page.keyboard.press('Escape')
    console.log(`PASS ${mode}: a pen's click without a move leaves no stroke`)
  } catch (error) {
    // Outside the repository: its asset check counts every untracked file.
    const shot = join(tmpdir(), `kition-sheet-ink-tools-${mode}-${which}-failure.png`)
    await page.screenshot({ path: shot })
    console.log(`screenshot: ${shot}`)
    await browser.close()
    await server.close()
    throw error
  }
}
assert.deepEqual(errors, [])
await browser.close()
await server.close()
