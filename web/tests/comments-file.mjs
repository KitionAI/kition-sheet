// Comments stored in the workbook, end to end in the editor, in a real browser:
// node tests/comments-file.mjs [chromium|webkit]
// Review › New Comment writes a thread on the selected cell through the comments panel; it takes a
// reply, its reply is edited, it is resolved, another thread is deleted, and going to the thread
// selects its cell. A note takes no reply until Convert to Comments makes it a thread. Saved, the
// .xlsx holds the threaded comments part (ids, writers' persons, times, the resolved thread), the
// persons part and each thread's placeholder; opened again from the file alone, every thread reads
// back as it was saved and the open ones are marked on the grid. A note shown by itself has its box
// on the grid, Show All Notes shows every note, and hovering a thread's marker previews it.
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
  // One step through the host's connection, as the editor runs it (origin `system`, not an
  // agent's); a refused step answers its error.
  const run = (command, params) => page.evaluate(async ([id, values]) => {
    try {
      const answer = await window.commentHost.connection().ai.run([{ command: id, params: values }], false, { origin: 'system' })
      return answer.completed?.[0]?.result ?? answer
    } catch (error) {
      return { refused: String(error?.message ?? error) }
    }
  }, [command, params])
  const markers = kit.getByTestId('sheet-comment-marker')
  const select = async (range) => {
    await kit.getByTestId('sheet-name-box').fill(range)
    await kit.getByTestId('sheet-name-box').press('Enter')
    await until(async () => (await kit.getByTestId('sheet-name-box').inputValue()) === range)
  }
  const threads = async () => {
    const list = await run('comment.list', {})
    return Array.isArray(list) ? list : []
  }
  const thread = async (cell) => (await threads()).find((t) => t.id.endsWith(`!${cell}`))
  const write = async (text) => {
    const field = kit.getByTestId('sheet-comments-panel-composer-input')
    await until(() => field.isVisible())
    await field.fill(text)
    await kit.getByTestId('sheet-comments-panel-composer-send').click()
  }
  return { page, kit, errors, until, run, markers, select, threads, thread, write }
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

let seed = null
try {
  {
    const { page, kit, errors, until, run, markers, select, threads, thread, write } = await open('role=editor&comments=0')
    await kit.getByTestId('ribbon-tab-review').click()

    // New Comment, through the comments panel, on the selected cell.
    await select('B3')
    await kit.getByTestId('sheet-cmd-comment.add').click()
    await write('Is the total right?')
    await until(async () => (await thread('B3')) != null)
    const first = await thread('B3')
    step('New Comment writes a thread on B3', JSON.stringify(texts(first)) === JSON.stringify(['Is the total right?']), JSON.stringify(await threads()))

    // Reply, edit the reply.
    await run('comment.reply', { id: first.id, body: 'Yes, checked' })
    await run('comment.edit', { id: first.id, comment: '1', body: 'Yes, checked twice' })

    // Choosing the thread in the comments panel goes to it: its cell is selected.
    await select('A1')
    const listed = kit.getByTestId('sheet-comments-panel-thread').filter({ hasText: 'Is the total right?' }).first()
    await until(() => listed.isVisible())
    await listed.getByTestId('sheet-comments-panel-thread-body').first().click()
    step('going to the thread selects B3', await until(async () => (await kit.getByTestId('sheet-name-box').inputValue()) === 'B3'), await kit.getByTestId('sheet-name-box').inputValue())

    // Resolved.
    await run('comment.resolve', { id: first.id })
    const answered = await thread('B3')
    step('the thread takes a reply, an edit of it and is resolved', JSON.stringify(texts(answered)) === JSON.stringify(['Is the total right?', 'Yes, checked twice']) && answered?.resolved === true, JSON.stringify(answered))

    // Another thread, deleted.
    await run('comment.add', { cell: 'B6', body: 'To be deleted' })
    const other = await thread('B6')
    await run('comment.delete', { id: other?.id })
    step('a deleted thread is gone', (await thread('B6')) == null, JSON.stringify(await threads()))

    // A note takes no reply; converted, it is a thread that does.
    await run('comment.addNote', { cell: 'D2', body: 'A note to convert' })
    const refused = await run('comment.reply', { cell: 'D2', body: 'Not on a note' })
    step('a note takes no reply', texts(await thread('D2')).length === 1 && JSON.stringify(refused).includes('convert'), JSON.stringify(refused))
    await run('comment.convertNotes', { range: 'D2' })
    await run('comment.reply', { cell: 'D2', body: 'Now it takes one' })
    const converted = await thread('D2')
    step('converted, the note is a thread with a reply', converted?.note === false && JSON.stringify(texts(converted)) === JSON.stringify(['A note to convert', 'Now it takes one']), JSON.stringify(converted))

    // Saved: the parts the format gives threaded comments.
    await page.evaluate(() => window.commentHost.connection().save())
    await until(async () => (await page.evaluate(() => window.commentHost.saved())) != null)
    seed = await page.evaluate(() => window.commentHost.saved())
    const parts = seed ? zipEntries(Buffer.from(seed.file, 'base64'), /^xl\/(threadedComments\/|comments|persons\/)[^/]*\.xml$/) : {}
    const threaded = Object.entries(parts).find(([name]) => name.startsWith('xl/threadedComments/'))?.[1] ?? ''
    const legacy = Object.entries(parts).find(([name]) => /^xl\/comments\d+\.xml$/.test(name))?.[1] ?? ''
    step('the threaded comments part holds both threads with their replies', ['Is the total right?', 'Yes, checked twice', 'A note to convert', 'Now it takes one'].every((text) => threaded.includes(text)) && !threaded.includes('To be deleted'), threaded)
    step('each comment has its id and time, the resolved thread is done', (threaded.match(/ dT="/g) ?? []).length === 4 && (threaded.match(/ id="\{/g) ?? []).length === 4 && threaded.includes('done="1"'), threaded)
    step('the persons part is written', Object.keys(parts).includes('xl/persons/person.xml'), Object.keys(parts).join(' '))
    step('each thread has its placeholder', (legacy.match(/<author>tc=\{/g) ?? []).length === 2 && legacy.includes('[Threaded comment]'), legacy)

    // Notes on the grid: a note shown by itself has its box; Show All Notes shows the others too;
    // hovering a thread's marker previews its first comment.
    await run('comment.addNote', { cell: 'F2', body: 'Shown by itself' })
    await run('comment.addNote', { cell: 'F6', body: 'Shown with all notes' })
    await run('comment.showNote', { cell: 'F2' })
    const boxes = kit.getByTestId('sheet-note-box')
    await until(async () => (await boxes.count()) === 1)
    step('a shown note has its box on the grid', (await boxes.count()) === 1 && (await boxes.first().textContent()) === 'Shown by itself', String(await boxes.count()))
    await kit.getByTestId('ribbon-tab-review').click()
    await kit.getByTestId('sheet-cmd-view.notes').click()
    await until(async () => (await boxes.count()) === 2)
    step('Show All Notes shows every note', (await boxes.count()) === 2, String(await boxes.count()))
    await kit.getByTestId('sheet-cmd-view.notes').click()
    await until(async () => (await boxes.count()) === 1)
    step('and shows them no more when pressed again', (await boxes.count()) === 1, String(await boxes.count()))
    const d2 = converted?.id
    await until(async () => (await markers.count()) > 0)
    await kit.locator(`[data-testid="sheet-comment-marker"][data-thread="${d2}"]`).hover()
    const preview = kit.getByTestId('sheet-comment-preview')
    await until(() => preview.isVisible())
    step('hovering a thread\'s marker previews its first comment', (await preview.textContent())?.includes('A note to convert'), await preview.textContent().catch(() => ''))

    step('no page errors', errors.length === 0, errors.join(' | '))
    await page.context().close()
  }

  // Opened again from the .xlsx alone: the threads are as they were saved.
  {
    const { page, kit, errors, until, markers, threads, thread } = await open('role=editor&comments=0&replica=0', seed)
    await until(async () => (await threads()).length === 2)
    const first = await thread('B3')
    const second = await thread('D2')
    step('reopened, the resolved thread reads back', JSON.stringify(texts(first)) === JSON.stringify(['Is the total right?', 'Yes, checked twice']) && first?.resolved === true, JSON.stringify(first))
    step('and the converted one', JSON.stringify(texts(second)) === JSON.stringify(['A note to convert', 'Now it takes one']) && second?.resolved === false && second?.note === false, JSON.stringify(second))
    await until(async () => (await markers.count()) === 1)
    step('the open thread is marked, the resolved one is not', (await markers.count()) === 1 && (await markers.first().getAttribute('data-thread')) === second?.id, String(await markers.count()))
    await kit.getByTestId('ribbon-tab-review').click()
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
