// Enter in the Name Box gives the keyboard back to the grid, in a real browser through the development
// host: node tests/name-box-enter.mjs [chromium|webkit]
import { startGate } from './gate-harness.mjs'

const h = await startGate({ prefix: 'NAME-' })
const { page, kit, step, section, until, ai, cellOf, goTo, openEditor } = h

try {
  await openEditor('')
  await ai([{ command: 'range.setValues', params: { range: 'A3', values: [['Rent']] } }])
  const box = kit.getByTestId('sheet-name-box')
  /** What a key typed after Enter does: the cell it went to gets the text. */
  const typesInTheCell = async (text) => {
    const back = await until(async () => (await box.evaluate((input) => input.ownerDocument.activeElement === input)) === false)
    await page.keyboard.type(text)
    await page.keyboard.press('Enter')
    await until(async () => (await cellOf('A3')).input === text)
    return back && (await cellOf('A3')).input === text
  }

  await section('NAME-1 the cell the grid is at, filled in again', async () => {
    await goTo('A3')
    await box.fill('A3')
    await box.press('Enter')
    step('NAME-1 the keyboard is in the grid again', await typesInTheCell('Rent 2027'))
  })

  await section('NAME-2 nothing typed', async () => {
    await goTo('A3')
    await box.click()
    await box.press('Enter')
    step('NAME-2 the keyboard is in the grid again', await typesInTheCell('Rent 2028'))
  })

  await section('NAME-3 the same cell typed by hand', async () => {
    await goTo('A3')
    await box.click()
    await page.keyboard.type('a3')
    await box.press('Enter')
    step('NAME-3 the keyboard is in the grid again', await typesInTheCell('Rent 2029'))
  })
} catch (error) {
  await h.finish(error)
}
await h.finish()
