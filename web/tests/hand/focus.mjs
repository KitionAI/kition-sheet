// The keyboard reaches the grid from the first key and keeps reaching it: a person's keys and clicks only, the engine's state read back through
// the development host. The first segment needs the editor just opened, nothing clicked.
// node tests/hand/focus.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

/** What holds the keyboard in the editor: a test id, else a class name. */
const focused = (e) => e.frame().evaluate(() => document.activeElement?.getAttribute('data-testid') ?? document.activeElement?.className ?? null)
/**
 * Records where the keyboard goes from now on (each focus change, ms since the start, and whether
 * the Find window was on the page), so a failure says which move took it (CI is the only place
 * the WebKit timing shows).
 */
const watchFocus = (e) =>
  e.frame().evaluate(() => {
    const start = performance.now()
    const name = (element) => element?.getAttribute?.('data-testid') ?? element?.className ?? element?.tagName ?? 'none'
    window.__focusTrail = [`start ${name(document.activeElement)}`]
    if (window.__focusWatch) document.removeEventListener('focusin', window.__focusWatch, true)
    window.__focusWatch = (event) => {
      window.__focusTrail.push(`${Math.round(performance.now() - start)}ms ${name(event.target)}${document.querySelector('[data-testid=sheet-goto]') ? ' (go to open)' : ''}`)
    }
    document.addEventListener('focusin', window.__focusWatch, true)
  })
const focusTrail = (e) => e.frame().evaluate(() => `focus: ${(window.__focusTrail ?? []).slice(-12).join(' > ')}; now ${document.activeElement?.getAttribute('data-testid') ?? document.activeElement?.className ?? 'none'}`)

const list = [
  ['first-key', async (e) => {
    // Nothing clicked yet: the workbook just opened, A1 drawn as the active cell.
    assert.equal((await e.details()).active, 'A1', 'A1 is the active cell')
    await e.page.keyboard.type('first', { delay: 20 })
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.value('A1')) === 'first')
    assert.equal(await e.value('A1'), 'first', 'typing right after the workbook opened goes into A1')
    assert.equal((await e.details()).active, 'A2', 'and Enter moves down')
    assert.equal(await e.active(), 'textarea.kui-text-sink', 'the grid has the keyboard')
  }],
  ['name-box', async (e) => {
    const box = e.kit.getByTestId('sheet-name-box')
    await box.click()
    for (const key of ['D', '5']) await e.page.keyboard.press(key)
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.details()).active === 'D5')
    assert.equal((await e.details()).active, 'D5', 'the Name Box goes to D5')
    await e.page.keyboard.type('named', { delay: 20 })
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.value('D5')) === 'named')
    assert.equal(await e.value('D5'), 'named', 'typing after the Name Box\'s Enter goes into D5')
    await e.page.keyboard.press('ArrowRight')
    await e.until(async () => (await e.details()).active === 'E6')
    assert.equal((await e.details()).active, 'E6', 'and the arrows move the active cell')
    // Escape in the Name Box gives the keyboard back too.
    await box.click()
    await e.page.keyboard.press('Escape')
    await e.wait(200)
    assert.equal(await e.active(), 'textarea.kui-text-sink', 'Escape in the Name Box gives the grid the keyboard')
  }],
  ['typing-scrolls-back', async (e) => {
    await e.click('B2')
    const box = await e.surface()
    await e.page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    await e.page.mouse.wheel(0, 3000)
    await e.until(async () => (await e.canvasState()).view.y > 2000)
    assert((await e.canvasState()).view.y > 2000, 'the view scrolled away from B2')
    await e.page.keyboard.type('blind', { delay: 20 })
    await e.until(async () => (await e.canvasState()).view.y < 100)
    const { view } = await e.canvasState()
    const [, y0, , y1] = (await e.details()).activeRect
    assert(view.y <= y0 && y1 - view.y <= box.height / view.zoom, `typing brings B2 back into view (view at ${view.y}, B2 at ${y0}–${y1})`)
    assert.equal((await e.details()).editing, true, 'B2 is being typed')
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.value('B2')) === 'blind')
    assert.equal(await e.value('B2'), 'blind', 'the text is in B2')
  }],
  ['closing-keeps-a-field', async (e) => {
    // A dialog closing gives the grid the keyboard a frame later; a field the person went to in
    // that frame (the Name Box) keeps it. gate-sheet-menu.mjs MENU-C99 lost the Name Box's Enter to
    // the grid on a loaded runner: Escape closed the Delete Sheet dialog, the Name Box was filled,
    // and then the grid took the keyboard.
    await e.click('A1')
    await watchFocus(e)
    await e.page.keyboard.press('Control+g')
    await e.until(() => e.kit.getByTestId('sheet-goto').isVisible(), 40)
    // The person presses Escape in the window once its field has the keyboard (a frame after the
    // window shows): before that, Escape is the grid's and leaves the window open.
    await e.until(async () => (await focused(e)) === 'sheet-goto-reference', 40)
    assert.equal(await focused(e), 'sheet-goto-reference', `Ctrl+G gives the Go To field the keyboard (${await focusTrail(e)})`)
    await e.frame().evaluate(() => {
      const field = document.activeElement
      field?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true, cancelable: true }))
      document.querySelector('[data-testid=sheet-name-box]')?.focus()
    })
    await e.wait(300)
    assert.equal(await e.kit.getByTestId('sheet-goto').count(), 0, `Escape closed the Go To window (${await focusTrail(e)})`)
    assert.equal(await focused(e), 'sheet-name-box', `the Name Box keeps the keyboard (${await focusTrail(e)})`)
    await e.page.keyboard.press('ControlOrMeta+a')
    await e.page.keyboard.type('C5')
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.details()).active === 'C5')
    assert.equal((await e.details()).active, 'C5', `its Enter goes to C5 (${await focusTrail(e)})`)
  }],
  ['find-opening', async (e) => {
    // The Find window chooses its first field a frame (and again 80 ms) after Cmd+F; the Name Box
    // clicked in that time keeps the keyboard. On WebKit under load the window showed before its
    // field had the keyboard, the Name Box was focused, and the Find field took the keyboard from
    // it (CI run 46177119383, the segment above). Here the Name Box takes the keyboard the moment
    // the window is put on the page, before either of its attempts.
    await e.click('A1')
    await watchFocus(e)
    await e.frame().evaluate(() => {
      const watcher = new MutationObserver(() => {
        if (!document.querySelector('[data-testid=sheet-goto]')) return
        watcher.disconnect()
        document.querySelector('[data-testid=sheet-name-box]')?.focus()
      })
      watcher.observe(document.body, { childList: true, subtree: true })
    })
    await e.page.keyboard.press('Control+g')
    await e.until(() => e.kit.getByTestId('sheet-goto').isVisible(), 40)
    await e.wait(300)
    assert.equal(await focused(e), 'sheet-name-box', `the Name Box keeps the keyboard while Go To opens (${await focusTrail(e)})`)
    await e.page.keyboard.press('ControlOrMeta+a')
    await e.page.keyboard.type('D7')
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.details()).active === 'D7')
    assert.equal((await e.details()).active, 'D7', `its Enter goes to D7 (${await focusTrail(e)})`)
    // The window is still open; its field takes the keyboard when clicked, and Escape closes it.
    await e.kit.getByTestId('sheet-goto-reference').click()
    await e.page.keyboard.press('Escape')
    await e.until(async () => (await e.kit.getByTestId('sheet-goto').count()) === 0, 30)
    assert.equal(await e.kit.getByTestId('sheet-goto').count(), 0, `Escape in its field closes the Go To window (${await focusTrail(e)})`)
  }],
]

await segments('focus', list, (which) => open({ which }))
