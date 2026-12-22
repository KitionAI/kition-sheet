// The formula bar while the engine answers late, in a real browser through the development host:
// node tests/formula-bar-late.mjs [chromium|webkit]
// The engine's answers are held back between going to a cell and its content reaching the field, as
// on a busy machine or in a large workbook: all the field's text is selected in between, and what
// is typed then replaces the cell's content.
import { startGate } from './gate-harness.mjs'

const h = await startGate({ prefix: 'LATE-' })
const { page, kit, step, section, until, ai, cellOf, goTo, formulaBar, openEditor } = h

// Runs in every frame before its scripts: while `holdAnswers` is on, a worker's messages wait.
await page.context().addInitScript(() => {
  const held = []
  let holding = false
  window.Worker = class extends window.Worker {
    constructor(...args) {
      super(...args)
      this.addEventListener('message', (event) => {
        if (!holding) return
        event.stopImmediatePropagation()
        held.push({ worker: this, data: event.data })
      })
    }
  }
  window.holdAnswers = () => {
    holding = true
  }
  window.releaseAnswers = () => {
    holding = false
    for (const { worker, data } of held.splice(0)) worker.dispatchEvent(new MessageEvent('message', { data }))
  }
})

try {
  await openEditor('')
  await ai([{ command: 'range.setValues', params: { range: 'A1', values: [['Rent', '1200', '']] } }])
  const field = kit.getByTestId('sheet-formula')
  const frame = () => page.frames().find((candidate) => candidate !== page.mainFrame())
  /** Goes from A1 to `cell`, does `meanwhile` in the field, and only then lets the cell's content come. */
  const goLate = async (cell, content, meanwhile) => {
    await goTo('A1')
    await until(async () => (await formulaBar()) === 'Rent')
    await frame().evaluate(() => window.holdAnswers())
    await kit.getByTestId('sheet-name-box').fill(cell)
    await kit.getByTestId('sheet-name-box').press('Enter')
    await field.evaluate(meanwhile)
    const before = await formulaBar()
    await frame().evaluate(() => window.releaseAnswers())
    const came = await until(async () => (await formulaBar()) === content)
    return before === 'Rent' && came
  }

  await section('LATE-1 select all, then type', async () => {
    const late = await goLate('B1', '1200', (target) => {
      target.focus()
      target.select()
    })
    step('LATE-1 the content came after the field was selected', late)
    await page.keyboard.insertText('1300')
    await field.press('Enter')
    await until(async () => (await cellOf('B1')).input !== '1200')
    step('LATE-1 what is typed replaces the content', (await cellOf('B1')).input === '1300', JSON.stringify((await cellOf('B1')).input))
  })

  await section('LATE-2 a caret, then type', async () => {
    await ai([{ command: 'range.setValues', params: { range: 'B1', values: [['1200']] } }])
    const late = await goLate('B1', '1200', (target) => {
      target.focus()
      target.setSelectionRange(target.value.length, target.value.length)
    })
    step('LATE-2 the content came after the field had its caret', late)
    await page.keyboard.insertText('5')
    await field.press('Enter')
    await until(async () => (await cellOf('B1')).input !== '1200')
    step('LATE-2 what is typed goes on after the content', (await cellOf('B1')).input === '12005', JSON.stringify((await cellOf('B1')).input))
  })
} catch (error) {
  await h.finish(error)
}
await h.finish()
