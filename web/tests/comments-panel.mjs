// The comments panel in the editor, in a real browser: node tests/comments-panel.mjs [chromium|webkit]
// On a host that finds people (`people.mention`) and tells them (`people.notify`), as the test host
// (tests/comments-host.html) offers with `people=1`, for a person the host names (`me`):
// - the panel's search narrows the list to the threads whose text matches; its filters show the
//   open, the resolved, all, and the person's own threads (written by them or mentioning them); its
//   sort puts the newest comment first and goes back to the workbook's order;
// - `@` in a new comment, a reply and an edit offers the host's people; the comment's mentions
//   reach comment.list, show marked in the panel, and the host is told once of the people each
//   post adds; saved, the .xlsx holds them as the format's mentions with the mentioned person in
//   the persons part by name only (no user id, KitCommon CM-C13), and opened again from the file
//   alone they read back the same, each named by its name;
// - a thread lives its whole life through the panel: new, reply, edit, go to, resolve, delete,
//   save and reopen.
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

/** The person the host names in these tests, and the editor's query for them. */
const ADA = { id: 'user:ada', name: 'Ada Park' }
const AS_ADA = `role=editor&comments=0&me=${encodeURIComponent(ADA.id)}&name=${encodeURIComponent(ADA.name)}`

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
  // One step through the host's connection (origin `system`: the writer is the one the call names).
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
    await until(async () => (await kit.getByTestId('sheet-name-box').inputValue()) === range)
  }
  const threads = async () => {
    const list = await run('comment.list', {})
    return Array.isArray(list) ? list : []
  }
  // A thread by its cell, its anchor's first cell (`Sheet1!H2`): its id is `thread:<object id>`.
  const thread = async (cell) => (await threads()).find((t) => cellOf(t) === cell)
  // The threads the panel lists, in its order (their ids).
  const listed = () => kit.getByTestId('sheet-comments-panel-thread').evaluateAll((all) => all.map((row) => row.getAttribute('data-thread')))
  const row = async (cell) => kit.locator(`[data-testid="sheet-comments-panel-thread"][data-thread="${(await thread(cell))?.id}"]`)
  const host = () => page.evaluate(() => ({ notices: window.commentHost.notices, queries: window.commentHost.mentionQueries }))
  // Types `text` at the end of a comment field, a key at a time (the field follows the caret).
  const typeIn = async (field, text) => {
    await field.evaluate((element) => {
      element.focus()
      element.setSelectionRange(element.value.length, element.value.length)
    })
    await field.pressSequentially(text, { delay: 20 })
  }
  // `@` and the start of a name in a comment field, then the person picked from the host's list.
  const mention = async (field, typed, name) => {
    await typeIn(field, typed)
    const offered = kit.getByTestId(`${await field.getAttribute('data-testid').then((id) => id.replace(/-input$/, ''))}-people`).getByText(name, { exact: true })
    await until(() => offered.isVisible())
    await offered.click()
  }
  const save = async () => {
    await page.evaluate(() => window.commentHost.connection().save())
    await until(async () => (await page.evaluate(() => window.commentHost.saved())) != null)
    return page.evaluate(() => window.commentHost.saved())
  }
  return { page, kit, errors, until, run, select, threads, thread, listed, row, host, typeIn, mention, save }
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

/** An element's attributes, `<person a="1" b="2"/>` -> `{ a: '1', b: '2' }`. */
const attributes = (element) => Object.fromEntries([...element.matchAll(/([\w:]+)="([^"]*)"/g)].map(([, key, value]) => [key, value]))
const texts = (t) => (t?.comments ?? []).map((c) => c.body)
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b)
/** Mentions in one key order, to compare them. */
const marksOf = (list) => (list ?? []).map(({ person, name, start, length }) => ({ person, name, start, length }))
const sameMarks = (a, b) => same(marksOf(a), marksOf(b))
/** A thread's cell: its anchor's first cell (`Sheet1!B2:D4` is on B2). */
const cellOf = (thread) => (thread?.anchor?.label ?? '').split('!').pop()?.split(':')[0]
/** Whether the threads `ids` are on `cells`, in that order (`cellAt`: each thread's cell by its id). */
const ends = (ids, cells, cellAt) => ids.length === cells.length && ids.every((id, i) => cellAt.get(id) === cells[i])

let seed = null
let mentioned = null
try {
  // Mentions in a new comment, a reply and an edit, as Ada; saved.
  {
    const { page, kit, errors, until, run, select, threads, thread, listed, row, host, typeIn, mention, save } = await open(`${AS_ADA}&people=1`)
    await kit.getByTestId('ribbon-tab-review').click()

    // Three threads by others, a second apart (their times order the newest first): B2 by Bo, the
    // oldest; F3 by Bo, resolved; D6 by Cy, which mentions Ada.
    await run('comment.add', { cell: 'B2', body: 'Budget total looks off', author: 'user:bo', name: 'Bo Chen' })
    await page.waitForTimeout(1100)
    await run('comment.add', { cell: 'F3', body: 'Rates confirmed', author: 'user:bo', name: 'Bo Chen' })
    await run('comment.resolve', { id: (await thread('F3'))?.id })
    await page.waitForTimeout(1100)
    await run('comment.add', { cell: 'D6', body: '@Ada Park check the regional split', author: 'user:cy', name: 'Cy Lee', mentions: [{ person: ADA.id, name: ADA.name, start: 0, length: 9 }] })
    await page.waitForTimeout(1100)

    // Ada's own thread, through the panel, mentioning Bo.
    await select('H2')
    await kit.getByTestId('sheet-cmd-comment.add').click()
    const composer = kit.getByTestId('sheet-comments-panel-composer-input')
    await until(() => composer.isVisible())
    await composer.fill('Please review ')
    await mention(composer, '@Bo', 'Bo Chen')
    await typeIn(composer, 'today')
    step('@ in a new comment asks the host for people', (await host()).queries.some((query) => 'bo chen'.startsWith(query.toLowerCase()) && query.length > 0), JSON.stringify((await host()).queries))
    step('the picked person is written into the text', (await composer.inputValue()) === 'Please review @Bo Chen today', await composer.inputValue())
    await kit.getByTestId('sheet-comments-panel-composer-send').click()
    await until(async () => (await thread('H2')) != null)
    const posted = await thread('H2')
    mentioned = { person: 'user:bo', name: 'Bo Chen', start: 14, length: 8 }
    step('the new comment is Ada\'s, with its mention in comment.list', posted?.comments?.[0]?.author === ADA.id && sameMarks(posted?.comments?.[0]?.mentions, [mentioned]), JSON.stringify(posted))
    await until(async () => (await host()).notices.length === 1)
    const [notice] = (await host()).notices
    step('the host is told once, of Bo', (await host()).notices.length === 1 && same(notice?.people, ['user:bo']) && notice?.message === 'Please review @Bo Chen today', JSON.stringify((await host()).notices))
    const marked = (await row('H2')).locator('.kui-comment-mention')
    await until(async () => (await marked.count()) === 1)
    step('the mention is marked in the panel', (await marked.count()) === 1 && (await marked.textContent()) === '@Bo Chen' && (await marked.getAttribute('data-person')) === 'user:bo', String(await marked.count()))

    // A reply that mentions Cy.
    await (await row('H2')).getByTestId('sheet-comments-panel-thread-body').first().click()
    const reply = (await row('H2')).getByTestId('sheet-comments-panel-thread-reply-input')
    await until(() => reply.isVisible())
    await typeIn(reply, 'Thanks, ')
    await mention(reply, '@Cy', 'Cy Lee')
    await (await row('H2')).getByTestId('sheet-comments-panel-thread-reply-send').click()
    await until(async () => (await thread('H2'))?.comments?.length === 2)
    const replied = await thread('H2')
    step('a reply\'s mention reaches comment.list', replied?.comments?.[1]?.body === 'Thanks, @Cy Lee' && sameMarks(replied?.comments?.[1]?.mentions, [{ person: 'user:cy', name: 'Cy Lee', start: 8, length: 7 }]), JSON.stringify(replied?.comments?.[1]))
    await until(async () => (await host()).notices.length === 2)
    step('and the host is told of Cy', (await host()).notices.length === 2 && same((await host()).notices[1]?.people, ['user:cy']), JSON.stringify((await host()).notices))

    // The reply edited to mention Bo as well: only Bo, whom the edit adds, is told.
    await (await row('H2')).getByTestId('sheet-comments-panel-thread-edit').last().click()
    const editor = (await row('H2')).getByTestId('sheet-comments-panel-thread-editor-input')
    await until(() => editor.isVisible())
    await typeIn(editor, ' and ')
    await mention(editor, '@Bo', 'Bo Chen')
    await (await row('H2')).getByTestId('sheet-comments-panel-thread-editor-send').click()
    await until(async () => (await thread('H2'))?.comments?.[1]?.mentions?.length === 2)
    const edited = (await thread('H2'))?.comments?.[1]
    step('an edit\'s mention reaches comment.list, the earlier one kept', edited?.body === 'Thanks, @Cy Lee and @Bo Chen' && sameMarks(edited?.mentions, [{ person: 'user:cy', name: 'Cy Lee', start: 8, length: 7 }, { person: 'user:bo', name: 'Bo Chen', start: 20, length: 8 }]), JSON.stringify(edited))
    await until(async () => (await host()).notices.length === 3)
    step('and the host is told of Bo only', (await host()).notices.length === 3 && same((await host()).notices[2]?.people, ['user:bo']), JSON.stringify((await host()).notices))

    // Saved: the format's mentions, the mentioned person in the persons part by name only.
    seed = await save()
    const parts = seed ? zipEntries(Buffer.from(seed.file, 'base64'), /^xl\/(threadedComments\/|persons\/)[^/]*\.xml$/) : {}
    const threaded = Object.entries(parts).filter(([name]) => name.startsWith('xl/threadedComments/')).map(([, part]) => part).join('')
    const persons = (parts['xl/persons/person.xml'] ?? '').match(/<person\b[^>]*>/g)?.map(attributes) ?? []
    const bo = persons.find((person) => person.displayName === 'Bo Chen')
    step('the persons part holds Bo, found by the people picker, by name only', bo?.userId === 'Bo Chen' && bo?.providerId === 'PeoplePicker' && Boolean(bo?.id), JSON.stringify(persons))
    step('and no user id of the host', !/user:/.test(parts['xl/persons/person.xml'] ?? '') && !/user:/.test(threaded), parts['xl/persons/person.xml'])
    const marks = (threaded.match(/<mention\b[^>]*>/g) ?? []).map(attributes)
    const first = marks.find((mark) => mark.mentionpersonId === bo?.id && mark.startIndex === '14')
    step('the threaded comment holds the mention of Bo at 14, 8 units long', first?.length === '8' && /^\{[0-9A-F-]+\}$/i.test(first?.mentionId ?? ''), JSON.stringify(marks))
    step('every mention is saved (Ada, Bo, Cy, Bo)', marks.length === 4, JSON.stringify(marks))
    step('no page errors', errors.length === 0, errors.join(' | '))
    await page.context().close()
  }

  // Search, filters and sort, on the saved workbook and its KDM state opened again with no thread
  // selected (the panel shows all threads again when a filter would hide the selected one).
  {
    const { page, kit, errors, until, threads, listed } = await open(`${AS_ADA}&people=1`, seed)
    await until(async () => (await threads()).length === 4)
    await kit.getByTestId('sheet-comments').click()
    await until(async () => (await listed()).length === 4)

    // Search: the threads whose text matches.
    const all = (await threads()).map((t) => t.id)
    const cellAt = new Map((await threads()).map((t) => [t.id, cellOf(t)]))
    const search = kit.getByTestId('sheet-comments-panel-search')
    await search.fill('regional')
    await until(async () => ends(await listed(), ['D6'], cellAt))
    step('search narrows the list to the matching thread', ends(await listed(), ['D6'], cellAt), JSON.stringify(await listed()))
    await search.fill('bo chen')
    await until(async () => (await listed()).length === 3)
    step('and searches the writers\' names', same([...(await listed())].sort(), all.filter((id) => cellAt.get(id) !== 'D6').sort()), JSON.stringify(await listed()))
    await search.fill('')
    await until(async () => (await listed()).length === 4)

    // Filters.
    const filter = async (name, cells) => {
      await kit.getByTestId(`sheet-comments-panel-filter-${name}`).click()
      const want = all.filter((id) => cells.includes(cellAt.get(id)))
      await until(async () => same(await listed(), want))
      const pressed = await kit.locator('[data-testid^="sheet-comments-panel-filter-"][aria-pressed="true"]').evaluateAll((all) => all.map((b) => b.getAttribute('data-testid')))
      step(`the ${name} filter shows ${cells.join(', ')}`, same(await listed(), want), `${JSON.stringify(await listed())} pressed ${JSON.stringify(pressed)}`)
    }
    step('the panel offers open, resolved, all and mine', (await kit.locator('[data-testid^="sheet-comments-panel-filter-"]').evaluateAll((all) => all.map((b) => b.getAttribute('data-testid')))).join() === ['open', 'resolved', 'all', 'mine'].map((f) => `sheet-comments-panel-filter-${f}`).join())
    await filter('open', ['B2', 'D6', 'H2'])
    await filter('resolved', ['F3'])
    await filter('mine', ['D6', 'H2'])
    await filter('all', ['B2', 'D6', 'F3', 'H2'])

    // Sort: the newest comment first, then the workbook's order again.
    const sort = kit.getByTestId('sheet-comments-panel-sort')
    step('the list is in the workbook\'s order at first', (await sort.inputValue()) === 'position' && same(await listed(), all), `${await sort.inputValue()} ${JSON.stringify(await listed())}`)
    await sort.selectOption('newest')
    const newest = ['H2', 'D6', 'F3', 'B2']
    await until(async () => ends(await listed(), newest, cellAt))
    step('sorted by newest, the newest comment comes first', ends(await listed(), newest, cellAt) && !same(newest.map((cell) => all.find((id) => cellAt.get(id) === cell)), all), JSON.stringify(await listed()))
    await sort.selectOption('position')
    await until(async () => same(await listed(), all))
    step('and back in the workbook\'s order', same(await listed(), all), JSON.stringify(await listed()))

    step('no page errors (search, filters, sort)', errors.length === 0, errors.join(' | '))
    await page.context().close()
  }

  // Opened again from the .xlsx alone: the mentions read back, each named by its name (the file
  // holds no user id), marked in the panel.
  {
    const { page, kit, errors, until, thread, row } = await open(`${AS_ADA}&people=1&kdm-state=0`, seed)
    await until(async () => (await thread('H2'))?.comments?.length === 2)
    const back = await thread('H2')
    step('reopened, the comment\'s mention is the same', sameMarks(back?.comments?.[0]?.mentions, [{ ...mentioned, person: mentioned.name }]), JSON.stringify(back))
    step('and the reply\'s', sameMarks(back?.comments?.[1]?.mentions, [{ person: 'Cy Lee', name: 'Cy Lee', start: 8, length: 7 }, { person: 'Bo Chen', name: 'Bo Chen', start: 20, length: 8 }]), JSON.stringify(back?.comments?.[1]))
    step('and Cy\'s mention of Ada', sameMarks((await thread('D6'))?.comments?.[0]?.mentions, [{ person: ADA.name, name: ADA.name, start: 0, length: 9 }]), JSON.stringify(await thread('D6')))
    await kit.getByTestId('sheet-comments').click()
    const marked = (await row('H2')).locator('.kui-comment-mention')
    await until(async () => (await marked.count()) === 1)
    step('the mention is marked in the panel again', (await marked.count()) === 1 && (await marked.getAttribute('data-person')) === 'Bo Chen')
    step('no page errors (reopened)', errors.length === 0, errors.join(' | '))
    await page.context().close()
  }

  // A thread's whole life through the panel.
  {
    const { page, kit, errors, until, select, thread, row, save } = await open(AS_ADA)
    await kit.getByTestId('ribbon-tab-review').click()
    const write = async (text) => {
      const field = kit.getByTestId('sheet-comments-panel-composer-input')
      await until(() => field.isVisible())
      await field.fill(text)
      await kit.getByTestId('sheet-comments-panel-composer-send').click()
    }
    await select('C4')
    await kit.getByTestId('sheet-cmd-comment.add').click()
    await write('Life of a thread')
    await until(async () => (await thread('C4')) != null)
    step('New Comment starts the thread on C4', same(texts(await thread('C4')), ['Life of a thread']), JSON.stringify(await thread('C4')))

    await (await row('C4')).getByTestId('sheet-comments-panel-thread-body').first().click()
    const reply = (await row('C4')).getByTestId('sheet-comments-panel-thread-reply-input')
    await until(() => reply.isVisible())
    await reply.fill('First reply')
    await (await row('C4')).getByTestId('sheet-comments-panel-thread-reply-send').click()
    await until(async () => (await thread('C4'))?.comments?.length === 2)
    step('Reply adds to it', same(texts(await thread('C4')), ['Life of a thread', 'First reply']), JSON.stringify(await thread('C4')))

    await (await row('C4')).getByTestId('sheet-comments-panel-thread-edit').last().click()
    const editor = (await row('C4')).getByTestId('sheet-comments-panel-thread-editor-input')
    await until(() => editor.isVisible())
    await editor.fill('First reply, edited')
    await (await row('C4')).getByTestId('sheet-comments-panel-thread-editor-send').click()
    await until(async () => (await thread('C4'))?.comments?.[1]?.body === 'First reply, edited')
    step('Edit changes the reply', same(texts(await thread('C4')), ['Life of a thread', 'First reply, edited']), JSON.stringify(await thread('C4')))

    await select('A1')
    await (await row('C4')).getByTestId('sheet-comments-panel-thread-body').first().click()
    step('going to the thread selects C4', await until(async () => (await kit.getByTestId('sheet-name-box').inputValue()) === 'C4'), await kit.getByTestId('sheet-name-box').inputValue())

    await (await row('C4')).getByTestId('sheet-comments-panel-thread-resolve').click()
    await until(async () => (await thread('C4'))?.resolved === true)
    step('Resolve resolves it', (await thread('C4'))?.resolved === true)

    await select('E4')
    await kit.getByTestId('sheet-cmd-comment.add').click()
    await write('To be deleted')
    await until(async () => (await thread('E4')) != null)
    const doomed = await row('E4')
    await doomed.getByTestId('sheet-comments-panel-thread-delete').first().click()
    await until(async () => (await thread('E4')) == null)
    step('Delete removes another thread', (await thread('E4')) == null && (await doomed.count()) === 0)

    const saved = await save()
    step('no page errors (life)', errors.length === 0, errors.join(' | '))
    await page.context().close()

    const again = await open(`${AS_ADA}&kdm-state=0`, saved)
    await again.until(async () => (await again.thread('C4')) != null)
    const back = await again.thread('C4')
    step('reopened, the thread is as it was: its reply edited, resolved', same(texts(back), ['Life of a thread', 'First reply, edited']) && back?.resolved === true && (await again.thread('E4')) == null, JSON.stringify(back))
    await again.kit.getByTestId('sheet-comments').click()
    await again.until(async () => (await again.row('C4')).isVisible())
    step('and listed in the panel', (await (await again.row('C4')).count()) === 1 && (await (await again.row('C4')).textContent())?.includes('Life of a thread'))
    step('no page errors (life, reopened)', again.errors.length === 0, again.errors.join(' | '))
    await again.page.context().close()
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
