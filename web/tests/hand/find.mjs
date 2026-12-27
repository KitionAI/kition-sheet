// Find and Replace in the editor frame's find bar, Go To in the editor's own window: Cmd+F and Ctrl+H
// open the bar at the top right of the grid (Ctrl+H, on a Mac Option+Cmd+F, with its Replace row), Ctrl+G opens Go To; the
// text typed finds the first match from the active cell, by rows, and the cell found becomes the
// active cell, in view; Enter the next one, Shift+Enter the one before; a match not there says so
// in the bar; Escape closes it and the grid has the keyboard, the active cell where it was found;
// the grid stays usable while it is open; Replace All is one undo step and says how many it
// replaced; Go To selects a reference and closes, an invalid one says so.
// A person's keys and clicks; the engine's state read back.
// node tests/hand/find.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, REPLACE, segments } from './harness.mjs'

const press = async (e, key, ms = 250) => {
  await e.page.keyboard.press(key)
  await e.wait(ms)
}
const bar = (e) => e.kit.getByTestId('sheet-find-bar')
const shown = (e) => bar(e).isVisible().catch(() => false)
const waitShown = async (e) => {
  await e.until(() => shown(e), 40)
  assert(await shown(e), 'the find bar is open')
}
const goTo = (e) => e.kit.getByTestId('sheet-goto')
const goToShown = (e) => goTo(e).isVisible().catch(() => false)
const activeIs = async (e, ref) => {
  await e.until(async () => (await e.details()).active === ref, 40)
  assert.equal((await e.details()).active, ref, `the active cell is ${ref}`)
}
/** Words of their own in T1:T21 (the sample workbook does not hold them): Zq1 in row 2, Zq10 in row 11. */
const words = async (e) => {
  await e.agent([{ command: 'range.setValues', params: { range: 'T1:T21', values: [['Name'], ...Array.from({ length: 20 }, (_, index) => [`Zq${index + 1}`])] } }])
}
/** Closes the bar if a segment left it open. */
const closeBar = async (e) => {
  if (await shown(e)) {
    await e.kit.getByTestId('sheet-find-bar-close').click()
    await e.until(async () => !(await shown(e)), 30)
  }
}
const closeGoTo = async (e) => {
  if (await goToShown(e)) {
    await e.kit.getByTestId('sheet-goto-close').click()
    await e.until(async () => !(await goToShown(e)), 30)
  }
}
const inView = async (e, ref) => {
  const at = await e.cellPoint(ref)
  const box = await e.surface()
  return at.x >= box.x && at.y >= box.y && at.x <= box.x + box.width && at.y <= box.y + box.height
}

const list = [
  ['find-keys', async (e) => {
    await words(e)
    await e.click('T1')
    await press(e, 'ControlOrMeta+f', 400)
    await waitShown(e)
    assert.equal(await e.active(), 'input.kui-find-input', 'the bar has the keyboard, in its find field')
    await e.page.keyboard.type('Zq1')
    // The text typed finds the first match from the active cell.
    await activeIs(e, 'T2')
    await press(e, 'Enter', 400)
    await activeIs(e, 'T11')
    assert(await inView(e, 'T11'), 'the cell found is in view')
    assert(/\d/.test(await e.kit.getByTestId('sheet-find-bar-count').innerText()), 'the bar says how many it found')
    await press(e, 'Escape', 400)
    await e.until(async () => !(await shown(e)), 30)
    assert.equal(await shown(e), false, 'Escape closes the bar')
    await e.until(async () => (await e.active()) === 'textarea.kui-text-sink', 30)
    assert.equal(await e.active(), 'textarea.kui-text-sink', 'the grid has the keyboard')
    assert.equal((await e.details()).active, 'T11', 'the active cell stays where it was found')
    await e.page.keyboard.type('x')
    await press(e, 'Enter', 400)
    await e.until(async () => (await e.value('T11')) === 'x')
    assert.equal(await e.value('T11'), 'x', 'typing goes into the cell found')
    await e.agent([{ command: 'cell.set', params: { cell: 'T11', input: 'Zq10' } }])
  }],
  ['find-again', async (e) => {
    await words(e)
    await e.click('T1')
    await press(e, 'ControlOrMeta+f', 400)
    await waitShown(e)
    await e.page.keyboard.type('Zq1')
    await activeIs(e, 'T2')
    // Cmd+F again in the bar: the bar's own (not the browser's Find), its text chosen.
    await press(e, 'ControlOrMeta+f', 400)
    assert.equal(await e.kit.locator('[data-testid=sheet-find-bar]').count(), 1, 'one bar')
    await e.page.keyboard.type('Zq2')
    assert.equal(await e.kit.getByTestId('sheet-find-bar-input').inputValue(), 'Zq2', 'the find text was chosen, so typing replaced it')
    await activeIs(e, 'T3')
    // Shift+Enter finds the one before (round to the last: Zq20 in T21).
    await press(e, 'Shift+Enter', 400)
    await activeIs(e, 'T21')
    await e.kit.getByTestId('sheet-find-bar-next').click()
    await activeIs(e, 'T3')
    await e.kit.getByTestId('sheet-find-bar-previous').click()
    await activeIs(e, 'T21')
    await closeBar(e)
  }],
  ['not-found', async (e) => {
    await words(e)
    await e.click('T1')
    await press(e, 'ControlOrMeta+f', 400)
    await waitShown(e)
    await press(e, 'ControlOrMeta+a', 100)
    await e.page.keyboard.type('nothere')
    const count = e.kit.getByTestId('sheet-find-bar-count')
    await e.until(async () => (await count.getAttribute('data-none')) != null, 40)
    assert((await count.getAttribute('data-none')) != null && (await count.innerText()).trim().length > 0, `the bar says it found nothing (${await count.innerText()})`)
    await e.kit.getByRole('button', { name: 'Find All', exact: true }).click()
    const status = e.kit.getByTestId('sheet-find-status')
    await status.waitFor()
    assert((await status.innerText()).includes('nothere'), 'Find All names the query with no matches')
    assert.equal(await e.kit.locator('.kui-toast').count(), 0, 'no notice pops up for it')
    assert.equal((await e.details()).active, 'T1', 'the active cell did not move')
    await closeBar(e)
  }],
  ['grid-stays-usable', async (e) => {
    await e.click('T1')
    await press(e, 'ControlOrMeta+f', 400)
    await waitShown(e)
    await e.click('U5')
    await e.page.keyboard.type('7')
    await press(e, 'Enter', 400)
    await e.until(async () => (await e.value('U5')) === 7)
    assert.equal(await e.value('U5'), 7, 'a click and typing go to the grid with the bar open')
    assert(await shown(e), 'the bar stays open')
    await closeBar(e)
    await e.agent([{ command: 'edit.clearContents', params: { range: 'U5' } }])
  }],
  ['replace-dialog', async (e) => {
    await words(e)
    await e.click('T1')
    await press(e, REPLACE, 400)
    await waitShown(e)
    assert(await e.kit.getByTestId('sheet-find-bar-replace-input').isVisible(), 'Ctrl+H opens with the Replace row')
    await e.kit.getByTestId('sheet-find-bar-input').fill('Zq')
    // The text typed finds T2 (T1, the active cell, holds no match).
    await activeIs(e, 'T2')
    await e.kit.getByTestId('sheet-find-bar-replace-input').fill('Rq')
    // Replace changes the active cell's match and finds the next.
    await e.kit.getByTestId('sheet-find-bar-replace').click()
    await e.until(async () => (await e.value('T2')) === 'Rq1')
    assert.equal(await e.value('T2'), 'Rq1', 'Replace changes the match in the active cell')
    await activeIs(e, 'T3')
    await e.kit.getByTestId('sheet-find-bar-replace-all').click()
    await e.until(async () => (await e.value('T21')) === 'Rq20')
    assert.equal(await e.value('T21'), 'Rq20', 'Replace All changes every match')
    assert.equal(await e.value('T3'), 'Rq2')
    const said = e.kit.locator('.kui-toast').filter({ hasText: /19/ })
    await e.until(() => said.first().isVisible(), 40)
    assert(await said.first().isVisible(), `Replace All says how many it replaced (${await e.kit.locator('.kui-toast').allInnerTexts()})`)
    await e.kit.getByTestId('sheet-find-bar-input').focus()
    await press(e, 'Escape', 400)
    await e.until(async () => (await e.active()) === 'textarea.kui-text-sink', 30)
    await press(e, 'ControlOrMeta+z', 500)
    await e.until(async () => (await e.value('T21')) === 'Zq20')
    assert.equal(await e.value('T21'), 'Zq20', 'one undo takes Replace All back')
    assert.equal(await e.value('T3'), 'Zq2')
    assert.equal(await e.value('T2'), 'Rq1', 'the Replace before it was a step of its own')
  }],
  ['go-to', async (e) => {
    await e.click('A1')
    await press(e, 'Control+g', 400)
    await e.until(() => goToShown(e), 40)
    assert(await e.kit.getByTestId('sheet-goto-reference').isVisible(), 'Ctrl+G opens Go To')
    await press(e, 'ControlOrMeta+a', 100)
    await e.page.keyboard.type('D5')
    await press(e, 'Enter', 400)
    await activeIs(e, 'D5')
    await e.until(async () => !(await goToShown(e)), 30)
    assert.equal(await goToShown(e), false, 'Go To closes the window')
    await e.until(async () => (await e.active()) === 'textarea.kui-text-sink', 30)
    assert.equal(await e.active(), 'textarea.kui-text-sink', 'the grid has the keyboard')
    await press(e, 'Control+g', 400)
    await e.until(() => goToShown(e), 40)
    await e.page.keyboard.type('T2:T4')
    await press(e, 'Enter', 400)
    await e.until(async () => (await e.details()).selection === 'T2:T4', 30)
    assert.equal((await e.details()).selection, 'T2:T4', 'Go To selects a range')
    await press(e, 'Control+g', 400)
    await e.until(() => goToShown(e), 40)
    await e.page.keyboard.type('!!')
    await press(e, 'Enter', 400)
    assert(await goToShown(e), 'an invalid reference keeps the window open')
    assert((await e.kit.getByTestId('sheet-goto-reference').inputValue()) === '!!')
    assert((await e.kit.getByTestId('sheet-goto-status').innerText()).length > 0, 'and says it is invalid')
    await closeGoTo(e)
  }],
  ['menu-opens-window', async (e) => {
    // Home › Find & Select › Replace opens the same bar, not the command's parameters.
    await e.click('A1')
    await e.kit.getByTestId('ribbon-tab-home').click()
    await e.wait(250)
    await e.kit.getByRole('button', { name: /Find & Select/ }).first().click()
    await e.kit.getByRole('menuitem').filter({ hasText: /^Replace/ }).first().click()
    await waitShown(e)
    assert(await e.kit.getByTestId('sheet-find-bar-replace-input').isVisible(), 'the menu opens the bar with its Replace row')
    assert.equal(await e.kit.getByTestId('command-dialog-run').count(), 0, 'no parameters dialog')
    await closeBar(e)
  }],
  ['sheet-options', async (e) => {
    await words(e)
    await e.click('T1')
    await e.kit.getByTestId('ribbon-tab-home').click()
    await e.kit.getByRole('button', { name: /Find & Select/ }).first().click()
    await e.kit.getByRole('menuitem').filter({ hasText: /^Find Options/ }).click()
    await waitShown(e)
    const options = e.kit.locator('.kui-find-host').getByTestId('sheet-find-options')
    await options.getByTestId('sheet-find-within').selectOption('workbook')
    await options.getByTestId('sheet-find-order').selectOption('columns')
    await options.getByTestId('sheet-find-look-in').selectOption('values')
    await options.getByTestId('sheet-find-whole').click()
    const input = e.kit.getByTestId('sheet-find-bar-input')
    await input.fill('Zq1')
    await activeIs(e, 'T2')
    await e.kit.getByRole('button', { name: 'Find All', exact: true }).click()
    const rows = options.getByTestId('sheet-find-results').getByRole('option')
    await rows.first().waitFor()
    assert.equal(await rows.count(), 1, 'only the entire cell matches')
    assert((await rows.first().innerText()).includes('T2'), 'Find All lists the matching cell')
    await e.kit.getByTestId('sheet-name-box').fill('A1')
    await e.kit.getByTestId('sheet-name-box').press('Enter')
    await activeIs(e, 'A1')
    await rows.first().click()
    await activeIs(e, 'T2')
    await input.fill('')
    assert.equal(await options.getByTestId('sheet-find-results').count(), 0, 'clearing the query clears Find All')
    await closeBar(e)
    await press(e, REPLACE)
    await waitShown(e)
    assert.equal(await options.getByTestId('sheet-find-within').inputValue(), 'workbook')
    assert.equal(await options.getByTestId('sheet-find-order').inputValue(), 'columns')
    assert.equal(await options.getByTestId('sheet-find-look-in').inputValue(), 'values')
    await input.fill('Zq1')
    await e.kit.getByTestId('sheet-find-bar-replace-input').fill('Exact')
    await e.kit.getByTestId('sheet-find-bar-replace-all').click()
    await e.until(async () => (await e.value('T2')) === 'Exact')
    assert.equal(await e.value('T2'), 'Exact')
    assert.equal(await e.value('T11'), 'Zq10', 'Replace All also matches the entire cell')
    await closeBar(e)
  }],
  ['zh-labels', async (e) => {
    // A page of its own in Chinese.
    const z = await open({ which: e.which, query: 'locale=zh-CN' })
    try {
      await z.click('A1')
      const english = /\b(Find|Replace|Go To|Match|Within|Search|Look in|Close|what|matchCase|wholeCell|Sheet|Workbook|Reference)\b/
      for (const key of ['ControlOrMeta+f', REPLACE]) {
        await press(z, key, 400)
        await waitShown(z)
        const host = z.kit.locator('.kui-find-host')
        await host.getByTestId('sheet-find-options').waitFor()
        const barText = await host.innerText()
        assert(!english.test(barText), `the find bar has no English words (${barText.replace(/\s+/g, ' ')})`)
        await closeBar(z)
      }
      await press(z, 'Control+g', 400)
      await z.until(() => goToShown(z), 40)
      const text = await goTo(z).innerText()
      assert(!english.test(text), `Go To has no English words (${text.replace(/\s+/g, ' ')})`)
      await closeGoTo(z)
    } finally {
      await z.close()
    }
  }],
]

await segments('find', list, (which) => open({ which }))
