// A comment thread about a range of cells, made by hand in the editor, in a real browser:
// node tests/comments-range.mjs [chromium|webkit]
// With B2:D4 selected, New Comment in the comments panel names the range and makes one thread about
// it (comment.list's anchor.label is the range), on B2, its active cell. While its marker is
// hovered, or the thread is selected in the panel, the range is outlined. With a cell inside the
// range selected, New Comment names the thread's range and the comment goes to that thread, and
// going to the thread from a cell inside the range finds it. A row inserted above moves the range:
// the label and the outline follow. Saved, the .xlsx has the comment on the active cell and the
// range in the thread's extension list; opened again from the file alone, the thread is about the
// range again.
// Two notes outside the range, on A2 and D5, mark where B2's top-left and D4's bottom-right
// corners are on the canvas: a marker stands at its cell's top-right corner.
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

const AS_ADA = 'role=editor&comments=0&me=user%3Aada&name=Ada%20Park'

/** Opens the workbook in the test host (tests/comments-host.html), or the one another page saved (`seed`). */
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
    try {
      const answer = await window.commentHost.connection().ai.run([{ command: id, params: values }], false, { origin: 'system' })
      return answer.completed?.[0]?.result ?? answer
    } catch (error) {
      return { refused: String(error?.message ?? error) }
    }
  }, [command, params])
  const select = async (range) => {
    await kit.getByTestId('sheet-name-box').fill(range)
    await kit.getByTestId('sheet-name-box').press('Enter')
    // The Name Box shows a range, or its active cell.
    await until(async () => [range, range.split(':')[0]].includes(await kit.getByTestId('sheet-name-box').inputValue()))
  }
  // The workbook's threads (not its notes).
  const threads = async () => {
    const list = await run('comment.list', {})
    return Array.isArray(list) ? list.filter((t) => t.note !== true) : []
  }
  // The id of the note or thread on `cell` (its anchor's first cell): an id is `thread:<object
  // id>`, not its place.
  const idAt = async (cell) => {
    const list = await run('comment.list', {})
    return (Array.isArray(list) ? list : []).find((t) => (t.anchor?.label ?? '').split('!').pop()?.split(':')[0] === cell)?.id
  }
  const marker = async (cell) => kit.locator(`[data-testid="sheet-comment-marker"][data-thread="${await idAt(cell)}"]`)
  const outline = kit.getByTestId('sheet-comment-range')
  const px = (value) => Number.parseFloat(value ?? '')
  // A marker's cell's top-right corner on the canvas (its target hangs left of it).
  const corner = async (cell) => {
    const [left, top] = await (await marker(cell)).evaluate((el) => [el.style.left, el.style.top])
    return { x: px(left) + 16, y: px(top) }
  }
  const box = async () => (await outline.evaluate((el) => [el.style.left, el.style.top, el.style.width, el.style.height])).map(px)
  // The outline covers from the top-left note's corner (the cell left of the range's first row)
  // to the bottom-right one's (the cell below the range's last column).
  const covers = async (topLeft, bottomRight) => {
    const [from, to] = [await corner(topLeft), await corner(bottomRight)]
    const want = [from.x, from.y, to.x - from.x, to.y - from.y]
    const got = await box()
    return { ok: got.length === 4 && got.every((v, i) => Math.abs(v - want[i]) < 0.6), detail: `${JSON.stringify(got)} vs ${JSON.stringify(want)}` }
  }
  const row = async (cell) => kit.locator(`[data-testid="sheet-comments-panel-thread"][data-thread="${await idAt(cell)}"]`)
  const write = async (text) => {
    const field = kit.getByTestId('sheet-comments-panel-composer-input')
    await until(() => field.isVisible())
    await field.fill(text)
    await kit.getByTestId('sheet-comments-panel-composer-send').click()
  }
  const away = () => page.mouse.move(5, 5)
  return { page, kit, errors, until, run, select, threads, marker, outline, covers, row, write, away }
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

const texts = (t) => (t?.comments ?? []).map((c) => c.body)
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b)

let seed = null
try {
  {
    const { page, kit, errors, until, run, select, threads, marker, outline, covers, row, write, away } = await open(AS_ADA)
    await kit.getByTestId('ribbon-tab-review').click()
    await run('comment.addNote', { cell: 'A2', body: 'Left of B2' })
    await run('comment.addNote', { cell: 'D5', body: 'Below D4' })

    // New Comment with B2:D4 selected: the new thread's field names the range.
    await select('B2:D4')
    await kit.getByTestId('sheet-cmd-comment.add').click()
    const fresh = kit.getByTestId('sheet-comments-panel-new-thread').locator('.kui-comment-anchor-label')
    await until(async () => /!B2:D4$/.test((await fresh.textContent()) ?? ''))
    step('the new thread\'s field names the range', /!B2:D4$/.test((await fresh.textContent()) ?? ''), await fresh.textContent())
    await write('About the block')
    await until(async () => (await threads()).length === 1)
    const [thread] = await threads()
    step('New Comment makes one thread about B2:D4, on B2', /^thread:/.test(thread?.id ?? '') && /!B2:D4$/.test(thread?.anchor?.label ?? '') && same(texts(thread), ['About the block']), JSON.stringify(await threads()))
    const label = (await row('B2')).getByTestId('sheet-comments-panel-thread-anchor').locator('.kui-comment-anchor-label')
    await until(() => label.isVisible())
    step('the panel names the thread\'s range', /!B2:D4$/.test((await label.textContent()) ?? ''), await label.textContent())

    // Outlined while hovered, and while selected in the panel.
    await away()
    await until(async () => (await (await marker('B2')).count()) === 1 && (await outline.count()) === 0)
    step('the range is not outlined at rest', (await outline.count()) === 0, String(await outline.count()))
    await (await marker('B2')).hover()
    await until(async () => (await outline.count()) === 1)
    let covered = await covers('A2', 'D5')
    step('hovering the thread\'s marker outlines B2:D4', (await outline.count()) === 1 && covered.ok, covered.detail)
    await away()
    await until(async () => (await outline.count()) === 0)
    await (await row('B2')).getByTestId('sheet-comments-panel-thread-body').first().click()
    await until(async () => (await outline.count()) === 1)
    covered = await covers('A2', 'D5')
    step('selecting the thread in the panel outlines B2:D4', (await outline.count()) === 1 && covered.ok, covered.detail)

    // A cell inside the range: New Comment names the thread's range and the comment goes to it.
    await select('D4')
    await kit.getByTestId('sheet-cmd-comment.add').click()
    await until(async () => /!B2:D4$/.test((await fresh.textContent()) ?? ''))
    step('with D4 selected, New Comment names the thread\'s range', /!B2:D4$/.test((await fresh.textContent()) ?? ''), await fresh.textContent())
    await write('Seen from D4')
    await until(async () => (await threads())[0]?.comments?.length === 2)
    step('and the comment goes to the range\'s thread', (await threads()).length === 1 && same(texts((await threads())[0]), ['About the block', 'Seen from D4']), JSON.stringify(await threads()))
    // Going to the comment of C3, a cell inside the range, finds the thread.
    const went = await run('comment.goto', { cell: `${thread.anchor.page}!C3` })
    step('going to its comment from C3 finds the thread', went?.id === thread.id, JSON.stringify(went))

    // A row inserted above: the thread is on B3 about B3:D5; its label and outline follow.
    await run('row.insert', { rows: '1:1' })
    await until(async () => /!B3:D5$/.test((await threads())[0]?.anchor?.label ?? ''))
    const moved = (await threads())[0]
    step('a row inserted above moves the range', moved?.id === thread.id && /!B3:D5$/.test(moved?.anchor?.label ?? ''), JSON.stringify(moved))
    await until(async () => /!B3:D5$/.test((await (await row('B3')).getByTestId('sheet-comments-panel-thread-anchor').locator('.kui-comment-anchor-label').textContent()) ?? ''))
    step('and the panel\'s label', /!B3:D5$/.test((await (await row('B3')).getByTestId('sheet-comments-panel-thread-anchor').locator('.kui-comment-anchor-label').textContent()) ?? ''))
    await away()
    await until(async () => (await (await marker('B3')).count()) === 1 && (await (await marker('D6')).count()) === 1)
    await (await marker('B3')).hover()
    await until(async () => (await outline.count()) === 1)
    covered = await covers('A3', 'D6')
    step('and the outline', (await outline.count()) === 1 && covered.ok, covered.detail)

    // Saved: the comment on the active cell, the range in its extension list.
    await page.evaluate(() => window.commentHost.connection().save())
    await until(async () => (await page.evaluate(() => window.commentHost.saved())) != null)
    seed = await page.evaluate(() => window.commentHost.saved())
    const parts = seed ? zipEntries(Buffer.from(seed.file, 'base64'), /^xl\/(threadedComments\/|comments)[^/]*\.xml$/) : {}
    const threaded = Object.entries(parts).filter(([name]) => name.startsWith('xl/threadedComments/')).map(([, part]) => part).join('')
    const legacy = Object.entries(parts).filter(([name]) => /^xl\/comments\d+\.xml$/.test(name)).map(([, part]) => part).join('')
    const top = threaded.match(/<threadedComment\b[^>]*\bref="B3"[^>]*>[\s\S]*?<\/threadedComment>/)?.[0] ?? ''
    step('the .xlsx has the thread on B3, its cell', top.includes('About the block') && /<comment\b[^>]*\bref="B3"/.test(legacy), `${threaded} ${legacy}`)
    step('and the range B3:D5 in the thread\'s extension list', /<extLst><x:ext uri="https:\/\/kition\.ai\/sheet\/comment-range"><k:range [^>]*ref="B3:D5"\/><\/x:ext><\/extLst>/.test(top), top)
    step('no page errors', errors.length === 0, errors.join(' | '))
    await page.context().close()
  }

  // Opened again from the .xlsx alone: the thread is about the range.
  {
    const { page, errors, until, threads, marker, outline, covers, away } = await open(`${AS_ADA}&kdm-state=0`, seed)
    await until(async () => (await threads()).length === 1)
    const [thread] = await threads()
    step('reopened, the thread is about B3:D5 again', /^thread:/.test(thread?.id ?? '') && /!B3:D5$/.test(thread?.anchor?.label ?? '') && same(texts(thread), ['About the block', 'Seen from D4']), JSON.stringify(thread))
    await away()
    await until(async () => (await (await marker('B3')).count()) === 1 && (await (await marker('D6')).count()) === 1)
    await (await marker('B3')).hover()
    await until(async () => (await outline.count()) === 1)
    const covered = await covers('A3', 'D6')
    step('and its range is outlined', (await outline.count()) === 1 && covered.ok, covered.detail)
    step('no page errors (reopened)', errors.length === 0, errors.join(' | '))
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
