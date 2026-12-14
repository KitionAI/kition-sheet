// Comments on a host that offers to keep comment threads (Kit UI protocol 2.6 section 7k), in a real
// browser: node tests/comments.mjs [chromium|webkit] [--host-comments]
// The test host offers comment services. By default New Comment still writes to the workbook.
// With host mode negotiated, new threads and marker presses go to the host. The file's existing
// threads remain readable in both modes.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { inflateRawSync } from 'node:zlib'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}

/** Opens the workbook in the mocked host (`role=…`, `comments=0`), or the one another page saved (`seed`). */
async function open(query, seed = null) {
  const page = await (await browser.newContext({ viewport: { width: 1440, height: 900 } })).newPage()
  if (seed) await page.addInitScript((saved) => { window.commentHostSeed = saved }, seed)
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(`${origin}/tests/comments-host.html?${query}`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent === 'open', null, { timeout: 60000 })
  const kit = page.frameLocator('#kit')
  await kit.getByTestId('ribbon-tab-review').waitFor({ timeout: 30000 })
  const until = async (check, tries = 100) => {
    for (let i = 0; i < tries; i += 1) {
      if (await check().catch(() => false)) return true
      await page.waitForTimeout(100)
    }
    return false
  }
  const run = (command, params) => page.evaluate(async ([id, values]) => {
    const answer = await window.commentHost.connection().ai.run([{ command: id, params: values }], false)
    return answer.completed[0]?.result ?? answer
  }, [command, params])
  const host = () => page.evaluate(() => ({ created: window.commentHost.created, activated: window.commentHost.activated, threads: window.commentHost.threads }))
  const markers = kit.getByTestId('sheet-comment-marker')
  const toasts = () => kit.locator('.kui-toast[data-level=error]').allTextContents().then((all) => all.join(' | '))
  // The person selects `range` through the Name Box: New Comment anchors to the person's
  // selection, which an agent's select.set leaves as it was (KHP C3b).
  const select = async (range) => {
    await kit.getByTestId('sheet-name-box').fill(range)
    await kit.getByTestId('sheet-name-box').press('Enter')
    await until(async () => (await kit.getByTestId('sheet-name-box').inputValue()) === range)
  }
  // The workbook's threads (`comment.list`), and the comments panel's new thread: its text, then Send.
  const threads = async () => {
    const list = await run('comment.list', {})
    return Array.isArray(list) ? list : []
  }
  const write = async (text) => {
    const field = kit.getByTestId('sheet-comments-panel-composer-input')
    await until(() => field.isVisible())
    await field.fill(text)
    await kit.getByTestId('sheet-comments-panel-composer-send').click()
  }
  const ids = async () => (await markers.evaluateAll((all) => all.map((marker) => marker.getAttribute('data-thread'))))
  return { page, kit, errors, until, run, host, markers, toasts, select, threads, write, ids }
}

/** The entries of a zip archive (stored or deflated) whose names match, as text. */
function zipEntries(zip, match) {
  let end = zip.length - 22
  while (end >= 0 && zip.readUInt32LE(end) !== 0x06054b50) end -= 1
  if (end < 0) return {}
  const found = {}
  let at = zip.readUInt32LE(end + 16)
  for (let entry = 0, count = zip.readUInt16LE(end + 10); entry < count; entry += 1) {
    const method = zip.readUInt16LE(at + 10)
    const size = zip.readUInt32LE(at + 20)
    const nameLength = zip.readUInt16LE(at + 28)
    const local = zip.readUInt32LE(at + 42)
    const name = zip.toString('utf8', at + 46, at + 46 + nameLength)
    if (match.test(name)) {
      const start = local + 30 + zip.readUInt16LE(local + 26) + zip.readUInt16LE(local + 28)
      const data = zip.subarray(start, start + size)
      found[name] = (method === 8 ? inflateRawSync(data) : data).toString('utf8')
    }
    at += 46 + nameLength + zip.readUInt16LE(at + 30) + zip.readUInt16LE(at + 32)
  }
  return found
}

async function hostComments(seed) {
  const { page, kit, errors, until, run, host, markers, select, threads, ids } = await open('role=editor&comments=host', { ...seed, threads: [] })
  const capabilities = await page.evaluate(() => window.commentHost.connection().capabilities)
  assert.equal(await page.evaluate(() => typeof window.commentHost.connection().hostComments?.reveal), 'function', 'Host review was not negotiated')
  step('both sides agree to host comments', ['comment-anchors', 'host-comments', 'comment-reveal'].every(id => capabilities.includes(id)), capabilities.join(' '))
  await kit.getByTestId('ribbon-tab-review').click()
  const remove = kit.getByTestId('sheet-cmd-comment.delete')
  step('Review cannot delete a file comment', !(await remove.count()) || await remove.isDisabled())
  await select('C3')
  const captured = await page.evaluate(() => window.commentHost.connection().hostComments.captureSelection())
  step('capturing a selection does not create a thread', (await host()).created.length === 0)
  await page.keyboard.press('ControlOrMeta+Alt+m')
  const created = await until(async () => (await host()).created.length === 1)
  const first = (await host()).created[0]?.anchor
  step('the shortcut hands the host a portable worksheet address', created && first?.page === 'Sheet1' && first?.label === 'Sheet1!C3' && /^sheet:[1-9]\d*$/.test(first.ids?.[0]), JSON.stringify(first))
  if (!created) throw new Error('the host composer did not open')
  assert.deepEqual(captured, first, 'capture and New Comment use the same worksheet address')
  await select('D4')
  await kit.getByTestId('sheet-cmd-comment.add').click()
  step('Review starts a second host thread', await until(async () => (await host()).created[1]?.anchor.label === 'Sheet1!D4'))
  await assert.rejects(run('comment.delete', { id: 'Sheet1!B4' }), /not allowed/)
  const modelRefused = await page.evaluate(async sheet => {
    const model = window.commentHost.connection().model
    const target = `comment:${sheet.slice('sheet:'.length)}!B4`
    const { loaded } = await model.batch({ ops: [], load: [{ target, fields: ['comments'] }] })
    for (const op of [
      { op: 'set', target, field: 'resolved', value: true },
      { op: 'text.set', target: loaded[0].fields.comments[0], field: 'body', text: 'Changed' },
    ]) {
      try {
        await model.batch({ ops: [op] })
        return false
      } catch (error) {
        if (error.data?.code !== 'read-only') throw error
      }
    }
    return true
  }, first.ids[0])
  step('the object model keeps both the thread and its message read-only', modelRefused)
  step('a file comment cannot be removed in host mode', (await threads()).length === 1 && JSON.stringify(await threads()).includes('Shortcut on B4'))
  step('both sources have cell markers', await until(async () => (await markers.count()) === 3), JSON.stringify(await ids()))
  const firstMarker = kit.locator('[data-thread="thread-1"]')
  await firstMarker.click()
  step('the host marker opens the external discussion', await until(async () => (await host()).activated[0] === 'thread-1'))
  step('the file panel stays closed', !(await kit.getByTestId('sheet-comments-panel').isVisible()))

  await page.evaluate(() => {
    window.commentHost.threads[0].resolved = true
    window.commentHost.show()
  })
  step('resolving the host thread removes its marker', await until(async () => !(await ids()).includes('thread-1')))

  await select('C3')
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('ControlOrMeta+Alt+m')
  step('the shortcut waits for the previous arrow key', await until(async () => (await host()).created[2]?.anchor.label === 'Sheet1!C4'))
  const batch = await page.evaluate(anchor => window.commentHost.connection().locateComments(Array(1002).fill(anchor)), first)
  assert.equal(batch.length, 1002)
  assert.ok(batch.every(Boolean), 'all valid addresses beyond the first thousand are found')
  await run('row.hide', { rows: '4:4' })
  step('hidden rows have no markers', await until(async () => (await markers.count()) === 0))
  await run('row.show', { rows: '4:4' })
  step('showing the row restores the markers', await until(async () => (await markers.count()) === 3))

  await select('B4')
  await page.keyboard.press('ControlOrMeta+c')
  await select('E6')
  await page.keyboard.press('Control+Alt+v')
  await kit.getByTestId('sheet-paste-special').waitFor()
  assert.equal(await kit.locator('#param-what option[value="comments"]').count(), 0)
  await kit.getByTestId('command-dialog-run').click()
  await kit.getByTestId('sheet-paste-special').waitFor({ state: 'hidden' })
  const paste = what => page.evaluate(value => window.commentHost.connection().ai.run([
    { command: 'edit.copy', params: { range: 'B4' } },
    { command: 'edit.pasteSpecial', params: { what: value, at: 'D5' } },
  ], false), what)
  await assert.rejects(paste('comments'), /read-only/)
  await paste('all')
  await run('edit.clearAll', { range: 'B4' })
  step('paste and clear preserve the only workbook thread', (await threads()).length === 1 && (await threads())[0].id === 'Sheet1!B4')
  await page.evaluate(() => window.commentHost.connection().save())
  const edited = await page.evaluate(() => window.commentHost.saved())
  assert.ok(edited, 'the edited workbook is saved')
  const parts = zipEntries(Buffer.from(edited.file, 'base64'), /^xl\/threadedComments\/[^/]*\.xml$/)
  assert.equal(Object.values(parts).join('').match(/Shortcut on B4/g)?.length, 1, 'one file comment survives saving')

  await run('sheet.insert', { name: 'Second sheet' })
  const other = { page: 'Second sheet', label: "'Second sheet'!B120" }
  const missing = { page: 'Missing', label: 'Missing!B4' }
  const located = await page.evaluate(anchors => window.commentHost.connection().locateComments(anchors), [first, other, missing, { page: 'Sheet1', label: 'Missing!B4' }])
  step('only valid sheet addresses are located', JSON.stringify(located) === '[true,true,false,false]', JSON.stringify(located))
  const reveal = anchor => page.evaluate(value => window.commentHost.connection().hostComments.reveal(value), anchor)
  step('an unknown sheet cannot be revealed', !await reveal(missing))
  step('a thread can be revealed without a marker', await reveal(first) && await until(async () => (await kit.getByTestId('sheet-status').textContent()).includes('C3')))
  await page.evaluate(anchor => {
    window.commentHost.threads.push({ id: 'far', anchor, count: 2, resolved: false })
    window.commentHost.show()
  }, other)
  step('reveal selects and scrolls across sheets', await reveal(other) && await until(async () => {
    const status = await kit.getByTestId('sheet-status').textContent()
    return status.includes('Second sheet') && status.includes('B120') && (await ids()).includes('far')
  }), await kit.getByTestId('sheet-status').textContent())
  await run('sheet.rename', { sheet: 'Sheet1', name: 'Old' })
  await run('sheet.insert', { name: 'Sheet1' })
  assert.equal(await reveal(first), false, 'a new sheet cannot inherit threads from a namesake')
  const reused = await page.evaluate(anchor => window.commentHost.connection().locateComments([anchor, { page: anchor.page, label: anchor.label }]), first)
  assert.deepEqual(reused, [false, true], 'only legacy addresses resolve by name alone')
  step('no page errors (host editor)', !errors.length, errors.join(' | '))
  await page.context().close()

  // Simulate a slow host restoring a saved viewport after the connection opens.
  {
    const slow = await open('role=viewer&comments=host&deferView=1', { ...edited, threads: [] })
    const results = await slow.page.evaluate(async anchor => {
      const controls = window.commentHost.connection().hostComments
      const superseded = controls.reveal({ page: 'Sheet1', label: 'Sheet1!A30' })
      const last = controls.reveal(anchor)
      await window.commentHost.connection().locateComments([anchor])
      window.commentHost.restoreView()
      return Promise.all([superseded, last])
    }, { page: 'Sheet1', label: 'Sheet1!B120' })
    assert.deepEqual(results, [false, true])
    step('the latest reveal wins over saved view restoration', await slow.until(async () => (await slow.kit.getByTestId('sheet-status').textContent()).includes('B120')))
    assert.equal((await slow.threads())[0]?.id, 'Sheet1!B4')
    await slow.page.context().close()
  }

  // A chart is a drawing. Its previous cell selection must not become a new thread.
  {
    const { default: init, SheetDocument } = await import('../public/engine/kition_sheet_kit.js')
    await init({ module_or_path: await readFile(new URL('../public/engine/kition_sheet_kit_bg.wasm', import.meta.url)) })
    const doc = SheetDocument.create('Chart.xlsx', 800, 600)
    doc.execute('range.setValues', JSON.stringify({ range: 'B4', values: [['City', 'Cost'], ['London', 50], ['New York', 70]] }))
    doc.execute('chart.insert', JSON.stringify({ range: 'B4:C6', kind: 'column', title: 'Budget', at: 'D4', width: 460, height: 270 }))
    const file = Buffer.from(doc.bytesAs('Chart.xlsx')).toString('base64')
    doc.free()
    const chart = await open('role=commenter&comments=host', { ...seed, file, threads: [] })
    await chart.kit.getByTestId('sheet-grid-workspace').click({ position: { x: 360, y: 175 } })
    const capture = () => chart.page.evaluate(() => window.commentHost.connection().hostComments.captureSelection())
    assert.equal(await capture(), null, 'a selected chart has no cell address')
    assert.equal(await chart.kit.getByTestId('sheet-cell-comment').count(), 0)
    await chart.page.keyboard.press('ControlOrMeta+Alt+m')
    await capture()
    assert.equal((await chart.host()).created.length, 0)
    await chart.page.context().close()
  }

  // Reopen just the saved workbook and the host's threads, without the saved replica.
  const saved = { ...seed, threads: [{ id: 'Sheet1!B4', anchor: { page: 'Sheet1', label: 'Sheet1!B4' }, count: 1, resolved: false }] }
  for (const role of ['commenter', 'viewer']) {
    const { page, kit, errors, until, host, markers, threads } = await open(`role=${role}&comments=host`, saved)
    const cellButton = kit.getByTestId('sheet-cell-comment')
    step(`the ${role} has no floating button before choosing a cell`, !await cellButton.isVisible())
    step('matching host and file ids remain separate', await until(async () => (await markers.count()) === 2))
    await markers.nth(1).click()
    step('the external marker activates the matching host id', await until(async () => (await host()).activated[0] === 'Sheet1!B4'))
    await kit.getByTestId('sheet-grid-workspace').click({ position: { x: 260, y: 150 } })
    if (role === 'commenter') {
      await cellButton.waitFor()
      const selected = await page.evaluate(() => window.commentHost.connection().hostComments.captureSelection())
      await cellButton.click()
      step('a reading-view cell click can start a host thread', await until(async () => (await host()).created.length === 1))
      const at = (await host()).created[0]?.anchor
      assert.deepEqual(selected, at, 'capture and the reading-view button use the same cell')
      step('the button uses the selected cell', at?.page === 'Sheet1' && at.label === `Sheet1!${await kit.getByTestId('sheet-name-box').inputValue()}`, JSON.stringify(at))
    } else {
      await page.keyboard.press('ControlOrMeta+Alt+m')
      step('a viewer cannot start a host thread', !(await cellButton.count()) && (await host()).created.length === 0)
    }
    await markers.first().click()
    const panel = kit.getByTestId('sheet-comments-panel')
    step('the file thread still opens read-only', await until(async () => (await panel.textContent()).includes('Shortcut on B4')) && (await host()).activated.length === 1 && !(await panel.locator('textarea, [contenteditable=true]').count()))
    step('no host thread entered the workbook', (await threads()).length === 1)
    step(`no page errors (host ${role})`, !errors.length, errors.join(' | '))
    await page.context().close()
  }
}

let seed = null
try {
  // The person who edits: New Comment writes the workbook's thread.
  {
    const { page, kit, errors, until, run, host, markers, toasts, select, threads, write, ids } = await open('role=editor')
    await kit.getByTestId('ribbon-tab-review').click()
    step('the comments panel is the kit\'s', (await kit.locator('.kui-frame-top [data-kit-ui-id="command:view.comments"]').count()) === 1)
    step('Review offers the file\'s New Comment', (await kit.getByTestId('sheet-cmd-comment.add').count()) === 1)
    step('and no New Comment for the host', (await kit.getByTestId('sheet-host-comment').count()) === 0)
    step('the file\'s other comment commands stay', (await kit.getByTestId('sheet-cmd-comment.delete').count()) === 1)
    step('host operations require opt-in', await page.evaluate(() => !window.commentHost.connection().capabilities.some(id => ['host-comments', 'comment-reveal', 'comment-pick'].includes(id))))
    step('the kit does not list comment-anchors', await page.evaluate(() => !window.commentHost.connection().capabilities.includes('comment-anchors')))

    await select('B3')
    await kit.getByTestId('sheet-cmd-comment.add').click()
    await write('Check B3')
    await until(async () => (await threads()).length === 1)
    const first = (await threads())[0]
    step('New Comment writes the thread into the workbook on B3', /!B3$/.test(first?.id ?? '') && JSON.stringify(first).includes('Check B3'), JSON.stringify(await threads()))
    step('nothing goes to the host\'s comment.create', (await host()).created.length === 0, JSON.stringify((await host()).created))
    await until(async () => (await markers.count()) === 1)
    step('the thread shows as a marker', (await markers.count()) === 1)
    step('the marker names its thread', (await markers.first().getAttribute('data-thread')) === first?.id, await markers.first().getAttribute('data-thread'))
    const before = await markers.first().boundingBox()

    await markers.first().click()
    await page.waitForTimeout(300)
    step('clicking the marker opens the thread in the comments panel', (await kit.getByTestId('sheet-comments-panel').textContent({ timeout: 1000 }).catch(() => ''))?.includes('Check B3') && (await host()).activated.length === 0, JSON.stringify((await host()).activated))
    step('and keeps the selection', (await kit.getByTestId('sheet-status').textContent()).includes('B3'), await kit.getByTestId('sheet-status').textContent())

    // Rows and a column inserted before the cell: the marker and the thread move with it.
    await run('row.insert', { rows: '1:2' })
    await run('column.insert', { cols: 'A:A' })
    await until(async () => {
      const box = await markers.first().boundingBox()
      return box != null && box.y > (before?.y ?? 0) + 30 && box.x > (before?.x ?? 0) + 30
    })
    const after = await markers.first().boundingBox()
    step('the marker follows inserted rows and columns', after && before && after.y > before.y + 30 && after.x > before.x + 30, `${JSON.stringify(before)} -> ${JSON.stringify(after)}`)
    const moved = (await threads())[0]
    step('the thread is at C5 now', /!C5$/.test(moved?.id ?? ''), JSON.stringify(moved))
    const located = await page.evaluate(async () => window.commentHost.connection().locateComments([{ ids: ['nowhere', 'r', 'c'], label: 'Sheet1!C5' }]))
    step('comments/locate finds no host anchor (the kit keeps none)', JSON.stringify(located) === '[false]', JSON.stringify(located))

    // The shortcut opens the panel's new thread on the selection.
    await select('B4')
    await page.keyboard.press('ControlOrMeta+Alt+m')
    await write('Shortcut on B4')
    await until(async () => (await threads()).length === 2)
    step('the shortcut writes a thread on B4', (await threads()).some((thread) => /!B4$/.test(thread.id) && JSON.stringify(thread).includes('Shortcut on B4')), JSON.stringify(await threads()))
    step('still nothing goes to comment.create, and no error', (await host()).created.length === 0 && (await toasts()) === '', `${JSON.stringify((await host()).created)} ${await toasts()}`)
    await until(async () => (await markers.count()) === 2)

    // A resolved thread is not marked.
    await run('comment.resolve', { id: moved.id })
    await until(async () => !(await ids()).includes(moved.id))
    step('a resolved thread has no marker', !(await ids()).includes(moved.id), JSON.stringify(await ids()))
    await run('comment.resolve', { id: moved.id, resolved: false })
    await until(async () => (await ids()).includes(moved.id))

    // The cell's row deleted: the thread goes with it.
    await run('row.delete', { rows: '5:5' })
    await until(async () => !(await ids()).includes(moved.id))
    step('a thread whose cell was deleted has no marker', !(await ids()).includes(moved.id) && (await markers.count()) === 1, JSON.stringify(await ids()))

    // A thread the host shows is not drawn.
    await page.evaluate(() => {
      window.commentHost.threads.push({ id: 'thread-host', anchor: { ids: ['nowhere', 'r', 'c'], label: 'Sheet1!B2' }, resolved: false, count: 1 })
      window.commentHost.show()
    })
    await page.waitForTimeout(500)
    step('a thread the host shows gets no marker', !(await ids()).includes('thread-host') && (await markers.count()) === 1, JSON.stringify(await ids()))

    // Saved, the .xlsx holds the workbook's comment.
    await page.evaluate(() => window.commentHost.connection().save())
    await until(async () => (await page.evaluate(() => window.commentHost.saved())) != null)
    seed = await page.evaluate(() => window.commentHost.saved())
    step('the workbook is saved with its replica', seed != null)
    const parts = seed ? zipEntries(Buffer.from(seed.file, 'base64'), /^xl\/(threadedComments\/|comments)[^/]*\.xml$/) : {}
    step('the saved .xlsx holds the comment', Object.values(parts).some((part) => part.includes('Shortcut on B4')) && !Object.values(parts).some((part) => part.includes('Check B3')), Object.keys(parts).join(' '))
    step('no page errors', errors.length === 0, errors.join(' | '))
    await page.context().close()
  }

  // A viewer: sees the workbook's threads and opens them, makes none.
  {
    const { page, kit, errors, until, host, markers, threads } = await open('role=viewer', seed)
    await kit.getByTestId('ribbon-tab-review').click()
    const add = kit.getByTestId('sheet-cmd-comment.add')
    step('a viewer gets no New Comment', ((await add.count()) === 0 || (await add.isDisabled())) && (await kit.getByTestId('sheet-host-comment').count()) === 0)
    await until(async () => (await markers.count()) === 1)
    const saved = (await threads())[0]
    step('a viewer sees the saved thread, not the one whose cell was deleted', (await markers.count()) === 1 && (await markers.first().getAttribute('data-thread')) === saved?.id && JSON.stringify(saved).includes('Shortcut on B4'), JSON.stringify(saved))
    await markers.first().click()
    await page.waitForTimeout(300)
    step('and clicking it opens the thread in the comments panel', (await kit.getByTestId('sheet-comments-panel').textContent({ timeout: 1000 }).catch(() => ''))?.includes('Shortcut on B4') && (await host()).activated.length === 0, JSON.stringify((await host()).activated))
    step('no page errors (viewer)', errors.length === 0, errors.join(' | '))
    await page.context().close()
  }

  // A commenter: a read-only workbook, and New Comment writes the workbook's thread.
  {
    const { page, kit, errors, until, host, markers, toasts, select, threads, write } = await open('role=commenter', seed)
    await kit.getByTestId('ribbon-tab-review').click()
    const add = kit.getByTestId('sheet-cmd-comment.add')
    step('a commenter gets New Comment', (await add.count()) === 1 && !(await add.isDisabled()))
    await select('C4')
    await add.click()
    await write('A commenter asks')
    await until(async () => (await threads()).length === 2)
    step('a commenter\'s comment is the workbook\'s thread', (await threads()).some((thread) => /!C4$/.test(thread.id) && JSON.stringify(thread).includes('A commenter asks')) && (await host()).created.length === 0, `${JSON.stringify(await threads())} ${JSON.stringify((await host()).created)} ${await toasts()}`)
    await until(async () => (await markers.count()) === 2)
    step('and shows as a marker beside the editor\'s', (await markers.count()) === 2)
    step('no page errors (commenter)', errors.length === 0, errors.join(' | '))
    await page.context().close()
  }

  // A host that offers no comment threads: the same New Comment.
  {
    const { page, kit, errors } = await open('comments=0')
    await kit.getByTestId('ribbon-tab-review').click()
    step('without a comment host, Review keeps the file\'s New Comment', (await kit.getByTestId('sheet-cmd-comment.add').count()) === 1 && (await kit.getByTestId('sheet-host-comment').count()) === 0)
    step('no page errors (no comment host)', errors.length === 0, errors.join(' | '))
    await page.context().close()
  }
  if (process.argv.includes('--host-comments')) await hostComments(seed)
} catch (error) {
  failures += 1
  console.log(`FAIL ${error.stack ?? error}`)
} finally {
  await browser.close()
  await server.close()
}
console.log(failures ? `${failures} failed (${which})` : `all passed (${which})`)
process.exit(failures ? 1 : 0)
