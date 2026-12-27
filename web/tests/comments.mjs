// Comments on a host that offers to keep comment threads (Kit UI protocol 2.6 section 7k), in a real
// browser: node tests/comments.mjs [chromium|webkit]
// A mocked host (tests/comments-host.html, as Kition One serves KitEmbed 1.7) offers comment anchors
// and comment.create; the kit does not take them, since comments are the workbook's own threads on
// every host (Q3). Review › New Comment writes the selected cell's thread into the workbook through
// the comments panel, its marker sits at the cell's top-right corner and follows inserted rows and
// columns, a click opens it in the panel, nothing reaches the host's comment.create or
// comments/activated, the host's own threads are not drawn, and the saved .xlsx holds the comments.
// A viewer sees the saved threads and opens them beside their markers but makes none; a commenter makes them in a read-only
// workbook; a host that offers no comment threads behaves the same.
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
    const answer = await run('comment.list', {})
    return Array.isArray(answer?.threads) ? answer.threads : []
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
    step('the kit does not list comment-anchors', await page.evaluate(() => !window.commentHost.connection().capabilities.includes('comment-anchors')))

    await select('B3')
    await kit.getByTestId('sheet-cmd-comment.add').click()
    await write('Check B3')
    await until(async () => (await threads()).length === 1)
    const first = (await threads())[0]
    step('New Comment writes the thread into the workbook on B3', /!B3$/.test(first?.anchor?.label ?? '') && JSON.stringify(first).includes('Check B3'), JSON.stringify(await threads()))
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
    step('the thread is at C5 now', /!C5$/.test(moved?.anchor?.label ?? ''), JSON.stringify(moved))
    const located = await page.evaluate(async () => window.commentHost.connection().locateComments([{ ids: ['nowhere', 'r', 'c'], label: 'Sheet1!C5' }]))
    step('comments/locate finds no host anchor (the kit keeps none)', JSON.stringify(located) === '[false]', JSON.stringify(located))

    // The shortcut opens the panel's new thread on the selection.
    await select('B4')
    await page.keyboard.press('ControlOrMeta+Alt+m')
    await write('Shortcut on B4')
    await until(async () => (await threads()).length === 2)
    step('the shortcut writes a thread on B4', (await threads()).some((thread) => /!B4$/.test(thread.anchor?.label ?? '') && JSON.stringify(thread).includes('Shortcut on B4')), JSON.stringify(await threads()))
    step('still nothing goes to comment.create, and no error', (await host()).created.length === 0 && (await toasts()) === '', `${JSON.stringify((await host()).created)} ${await toasts()}`)
    await until(async () => (await markers.count()) === 2)

    // A resolved thread is not marked (once it is not the selected one: the B3 thread stays
    // selected since its marker was clicked, and its id no longer changes as its cell moves).
    const other = (await threads()).find((thread) => thread.id !== moved.id)
    await markers.and(kit.locator(`[data-thread="${other?.id}"]`)).click()
    await run('comment.resolve', { id: moved.id })
    await until(async () => !(await ids()).includes(moved.id))
    step('a resolved thread has no marker', !(await ids()).includes(moved.id), JSON.stringify(await ids()))
    await run('comment.resolve', { id: moved.id, resolved: false })
    await until(async () => (await ids()).includes(moved.id))

    // The cell's row deleted: the thread has no cell any more, so no marker, and stays in the list.
    await run('row.delete', { rows: '5:5' })
    await until(async () => !(await ids()).includes(moved.id))
    step('a thread whose cell was deleted has no marker', !(await ids()).includes(moved.id) && (await markers.count()) === 1, JSON.stringify(await ids()))
    const left = await threads()
    step('and is the last of the list, without a cell', left.length === 2 && left[1].id === moved.id && left[1].orphaned === true && JSON.stringify(left[1]).includes('Check B3'), JSON.stringify(left))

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
    step('the workbook is saved with its KDM state', seed != null)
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
    // Read once the document is there: before, nobody is offered a command.
    await until(async () => (await markers.count()) === 1)
    step('a viewer gets no New Comment', ((await add.count()) === 0 || (await add.isDisabled())) && (await kit.getByTestId('sheet-host-comment').count()) === 0)
    const saved = (await threads())[0]
    step('a viewer sees the saved thread, not the one whose cell was deleted', (await markers.count()) === 1 && (await markers.first().getAttribute('data-thread')) === saved?.id && JSON.stringify(saved).includes('Shortcut on B4'), JSON.stringify(saved))
    await markers.first().click()
    await page.waitForTimeout(300)
    // The thread shows beside its mark (comments-by-hand-1216, plan section 5.2 D1).
    const beside = kit.getByTestId(`sheet-comment-marker-${saved?.id}-popover`)
    step('and clicking it shows the thread beside its mark', (await beside.textContent({ timeout: 1000 }).catch(() => ''))?.includes('Shortcut on B4') && (await host()).activated.length === 0, JSON.stringify((await host()).activated))
    step('no page errors (viewer)', errors.length === 0, errors.join(' | '))
    await page.context().close()
  }

  // A commenter: a read-only workbook, and New Comment writes the workbook's thread.
  {
    const { page, kit, errors, until, host, markers, toasts, select, threads, write } = await open('role=commenter', seed)
    await kit.getByTestId('ribbon-tab-review').click()
    const add = kit.getByTestId('sheet-cmd-comment.add')
    // A command is offered once the document is there.
    const offered = async () => (await add.count()) === 1 && !(await add.isDisabled())
    await until(offered)
    step('a commenter gets New Comment', await offered())
    await select('C4')
    await add.click()
    await write('A commenter asks')
    await until(async () => (await threads()).some((thread) => /!C4$/.test(thread.anchor?.label ?? '')))
    step('a commenter\'s comment is the workbook\'s thread', (await threads()).some((thread) => /!C4$/.test(thread.anchor?.label ?? '') && JSON.stringify(thread).includes('A commenter asks')) && (await host()).created.length === 0, `${JSON.stringify(await threads())} ${JSON.stringify((await host()).created)} ${await toasts()}`)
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
} catch (error) {
  failures += 1
  console.log(`FAIL ${error.stack ?? error}`)
} finally {
  await browser.close()
  await server.close()
}
console.log(failures ? `${failures} failed (${which})` : `all passed (${which})`)
process.exit(failures ? 1 : 0)
