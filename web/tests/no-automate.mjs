// The kit has no macros or scripts (owner, 2026-12-09), in a real browser through the development host:
// node tests/no-automate.mjs [chromium|webkit]
// Classic and Menus show no Automate tab or menu, View shows no Macros, the command palette finds
// none of Record Actions, New Script, All Scripts or Macros, and an agent's script.new or
// view.macros is refused as a command the kit does not have.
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
const ai = (steps) => page.evaluate(async (steps) => (await window.devHost.connection().ai.run(steps, false)).completed.map((step) => step.result), steps)
const SCRIPTS = ['script.record', 'script.new', 'script.list', 'view.macros']
const TITLES = ['Record Actions', 'New Script', 'All Scripts', 'Macros']

try {
  for (const mode of ['classic', 'menus']) {
    await page.goto(`${origin}/dev.html?modes=${mode}&locale=en-US`)
    await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
    await page.waitForTimeout(500)
    await kit.getByTestId('ribbon-tab-view').or(kit.getByRole('button', { name: 'View', exact: true })).first().waitFor()
    assert.equal(await kit.getByTestId('ribbon-tab-automate').count(), 0, `${mode}: no Automate tab`)
    assert.equal(await kit.getByText('Automate', { exact: true }).count(), 0, `${mode}: no Automate menu`)
    // View's ribbon (Classic) or menu (Menus) has no Macros.
    await kit.getByTestId('ribbon-tab-view').or(kit.getByRole('button', { name: 'View', exact: true })).first().click()
    await page.waitForTimeout(300)
    for (const title of TITLES) assert.equal(await kit.getByRole('button', { name: title, exact: true }).count(), 0, `${mode}: View shows no ${title}`)
    for (const command of SCRIPTS) assert.equal(await kit.locator(`[data-command="${command}"], [data-testid$="${command}"]`).count(), 0, `${mode}: no control runs ${command}`)
    await page.keyboard.press('Escape')
    console.log(`PASS ${mode}: no Automate tab or menu, and View shows no Macros`)
  }

  // The command palette finds no script command.
  await kit.locator('.kui-text-sink').focus()
  await page.keyboard.press('ControlOrMeta+Shift+P')
  const field = kit.getByTestId('kit-palette-field').or(kit.locator('[data-testid$="-palette-field"]')).first()
  await field.waitFor()
  // It finds commands (Freeze Panes), so finding none below is the palette's answer.
  await field.fill('Freeze Panes')
  await page.waitForTimeout(150)
  assert.ok((await kit.locator('[data-testid$="-palette-item"]').allTextContents()).some((row) => row.startsWith('Freeze Panes')), 'the palette finds Freeze Panes')
  for (const title of TITLES) {
    await field.fill(title)
    await page.waitForTimeout(150)
    const rows = await kit.locator('[data-testid$="-palette-item"]').allTextContents()
    assert.ok(!rows.some((row) => row.startsWith(title)), `the palette finds no ${title}: ${rows}`)
  }
  await page.keyboard.press('Escape')
  console.log('PASS the command palette finds no script command')

  // The kit has no such commands: an agent's call names a command the kit does not have.
  for (const command of SCRIPTS) {
    const outcome = await page.evaluate(async (command) => {
      try {
        const answer = await window.devHost.connection().ai.run([{ command, params: {} }], false)
        return { ran: (answer?.completed ?? []).length > 0 && !answer?.error, answer: JSON.stringify(answer).slice(0, 300) }
      } catch (error) {
        return { ran: false, answer: String(error?.message ?? error) }
      }
    }, command)
    assert.equal(outcome.ran, false, `${command} ran: ${outcome.answer}`)
  }
  assert.deepEqual(errors, [])
  console.log('PASS an agent has no script or macro command')
} catch (error) {
  // Outside the repository: its asset check counts every untracked file.
  const shot = join(tmpdir(), `kition-sheet-no-automate-${which}-failure.png`)
  await page.screenshot({ path: shot })
  console.log(`screenshot: ${shot}`)
  throw error
} finally {
  await browser.close()
  await server.close()
}
