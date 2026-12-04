// The editor saves on its own: a person types into a cell, and about a second later the workbook
// is saved through the host without Save and without a notice; the top bar says Saved.
// node tests/hand/autosave.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

const list = [
  ['autosave', async (e) => {
    const version = () => e.page.evaluate(() => window.devHost.files.get('Sample.xlsx')?.version ?? 0)
    assert(await e.until(async () => (await e.kit.getByTestId('sheet-save').count()) === 0, 100), 'nothing unsaved to start with')
    const before = await version()
    await e.click('B2')
    await e.page.keyboard.type('Saved by itself')
    const typed = Date.now()
    await e.page.keyboard.press('Enter')
    assert(await e.until(async () => (await e.value('B2')) === 'Saved by itself'), 'B2 takes the text')
    assert(await e.until(async () => (await version()) > before, 60), `the edit saves without Save (${before} → ${await version()})`)
    const after = Date.now() - typed
    assert(after >= 800, `it waits about a second after the edit before it saves (${after} ms)`)
    assert(await e.until(async () => (await e.kit.getByTestId('sheet-save-state').getAttribute('data-state').catch(() => null)) === 'saved', 40), 'and the top bar says Saved')
    assert.equal(await e.kit.getByTestId('sheet-save').count(), 0, 'no Save button left')
    assert.equal(await e.kit.locator('.kui-toast').count(), 0, 'no notice for a save the person did not ask for')
  }],
]

await segments('autosave', list, (which) => open({ which, autosave: true }))
