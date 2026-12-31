// Page Layout's theme entries must wait for input: they used to run with empty parameters.
import assert from 'node:assert/strict'
import { startGate } from './gate-harness.mjs'

const h = await startGate({ prefix: 'THEME-' })
const { kit, details, exec, openEditor, saveAndReopen, step, touch, zipPart, finish } = h

const themePart = () => zipPart('xl/theme/theme1.xml')
const dialog = kit.getByRole('dialog')
const apply = dialog.getByTestId('command-dialog-run')
const openTheme = async (id) => {
  await kit.getByRole('tab', { name: '页面布局', exact: true }).click()
  await kit.getByTestId(`sheet-cmd-theme.${id}`).click()
}
const editTheme = async (id) => {
  await openTheme(id)
  await dialog.waitFor({ timeout: 3000 })
  assert.equal(await apply.isEnabled(), false, `${id} waits for input`)
}
const choosePalette = async (id, name) => {
  await editTheme(id)
  await dialog.getByRole('combobox').selectOption(name)
  await apply.click()
  await dialog.waitFor({ state: 'hidden' })
  await saveAndReopen()
}

try {
  await openEditor('')
  // An imported theme may use the name of a built-in palette but have different colours.
  const colors = Array.from({ length: 12 }, (_, index) => ({ rgb: `#7444${(128 + index).toString(16)}` }))
  await exec('theme.set', { name: 'Ocean', colors })
  await saveAndReopen()
  const original = await themePart()
  assert.match(original, /name="Ocean"/)
  assert.match(original, /744484/)

  for (const id of ['set', 'colors', 'fonts']) {
    await editTheme(id)
    await dialog.press('Escape')
    await dialog.waitFor({ state: 'hidden' })
    assert.equal((await details()).canUndo, false, `${id} does not edit before confirmation`)
  }
  await openTheme('effects')
  await kit.getByText('目前无法更改工作簿的主题效果。', { exact: true }).waitFor({ timeout: 3000 })
  await kit.getByRole('dialog').press('Escape')
  await dialog.waitFor({ state: 'hidden' })
  assert.equal((await details()).canUndo, false)
  await touch()
  await saveAndReopen()
  assert.equal(await themePart(), original)
  step('THEME-C1 Opening or cancelling leaves a custom palette unchanged', true)

  await choosePalette('set', 'Slate')
  assert.match(await themePart(), /name="Slate"/)
  assert.match(await themePart(), /4F6D8A/)
  await choosePalette('colors', 'Classic')
  assert.match(await themePart(), /name="Classic"/)
  assert.match(await themePart(), /156082/)
  step('THEME-C2 An explicitly chosen theme or colour preset survives reopening', true)

  await editTheme('fonts')
  await dialog.locator('#param-major').fill('Georgia')
  assert.equal(await apply.isEnabled(), false)
  await dialog.locator('#param-minor').fill('Arial')
  await apply.click()
  await saveAndReopen()
  const updated = await themePart()
  assert.match(updated, /a:majorFont><a:latin typeface="Georgia"/)
  assert.match(updated, /a:minorFont><a:latin typeface="Arial"/)
  assert.match(updated, /156082/)
  step('THEME-C3 Confirmed theme fonts survive reopening with the existing colours', true)
  assert.deepEqual(h.errors, [])
  await finish()
} catch (error) {
  await finish(error)
}
