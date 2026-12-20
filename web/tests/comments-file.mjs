// Comments stored in the workbook, end to end in the editor, in a real browser:
// node tests/comments-file.mjs [chromium|webkit]
// Review › New Comment writes a thread on the selected cell through the comments panel; it takes a
// reply, its reply is edited, it is resolved, another thread is deleted, and going to the thread
// selects its cell. A note takes no reply until Convert to Comments makes it a thread. Saved, the
// .xlsx holds the threaded comments part (ids, writers' persons, times, the resolved thread), the
// persons part and each thread's placeholder; opened again from the file alone, every thread reads
// back as it was saved and the open ones are marked on the grid. A note shown by itself has its box
// on the grid, Show All Notes shows every note, and hovering a thread's marker previews it. A note
// whose file places its box (the VML note shape's x:Anchor) is drawn there, over the columns and
// rows the anchor names, with the file's fill, border and text runs; it follows a hidden column and
// moves with its cell.
import { crc32, inflateRawSync } from 'node:zlib'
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
  // A thread by its cell: its anchor's label (`Sheet1!B3`); its id is `thread:<object id>`.
  const thread = async (cell) => (await threads()).find((t) => t.anchor?.label?.endsWith(`!${cell}`))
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

/** A zip archive of stored (uncompressed) entries, `[name, text]`. */
function storedZip(entries) {
  const parts = []
  const central = []
  let offset = 0
  for (const [name, text] of entries) {
    const data = Buffer.from(text, 'utf8')
    const file = Buffer.from(name, 'utf8')
    const crc = crc32(data)
    const local = Buffer.alloc(30)
    local.writeUInt32LE(0x04034b50, 0)
    local.writeUInt16LE(20, 4)
    local.writeUInt16LE(0x0800, 6)
    local.writeUInt32LE(crc, 14)
    local.writeUInt32LE(data.length, 18)
    local.writeUInt32LE(data.length, 22)
    local.writeUInt16LE(file.length, 26)
    const entry = Buffer.alloc(46)
    entry.writeUInt32LE(0x02014b50, 0)
    entry.writeUInt16LE(20, 4)
    entry.writeUInt16LE(20, 6)
    entry.writeUInt16LE(0x0800, 8)
    entry.writeUInt32LE(crc, 16)
    entry.writeUInt32LE(data.length, 20)
    entry.writeUInt32LE(data.length, 24)
    entry.writeUInt16LE(file.length, 28)
    entry.writeUInt32LE(offset, 42)
    parts.push(local, file, data)
    central.push(entry, file)
    offset += 30 + file.length + data.length
  }
  const directory = Buffer.concat(central)
  const end = Buffer.alloc(22)
  end.writeUInt32LE(0x06054b50, 0)
  end.writeUInt16LE(entries.length, 8)
  end.writeUInt16LE(entries.length, 10)
  end.writeUInt32LE(directory.length, 12)
  end.writeUInt32LE(offset, 16)
  return Buffer.concat([...parts, directory, end])
}

/**
 * A workbook written by hand from the specifications (ISO/IEC 29500-1 18.7 comments, 29500-4 the
 * VML note shape): on sheet Review, a shown note on B2 whose box covers D2 (10 px in, 4 px down) to
 * F6 (20 px across, 6 px down), in runs (a bold blue writer's line, plain text, a red italic word),
 * filled #dbe8f5 with a #c00000 border; and hidden plain notes on A6, C9, D9 and E9, whose markers
 * show where columns D, E and F and row 6 begin.
 */
function placedNoteWorkbook() {
  const main = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
  const rels = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
  const pkg = 'http://schemas.openxmlformats.org/package/2006/relationships'
  const plain = [['A6', 5, 0], ['C9', 8, 2], ['D9', 8, 3], ['E9', 8, 4]]
  const comments = [
    `<comment ref="B2" authorId="0"><text><r><rPr><b/><sz val="9"/><color rgb="FF1F3864"/><rFont val="Arial"/></rPr><t>Cy Park:</t></r><r><rPr><sz val="9"/><rFont val="Arial"/></rPr><t xml:space="preserve">\nThe total leaves out </t></r><r><rPr><i/><sz val="9"/><color rgb="FFB00020"/><rFont val="Arial"/></rPr><t>returns</t></r></text></comment>`,
    ...plain.map(([ref]) => `<comment ref="${ref}" authorId="1"><text><t>Edge ${ref}</t></text></comment>`),
  ].join('')
  const shape = (n, row, column, anchor, visible, fill, stroke) =>
    `<v:shape id="_x0000_s${1024 + n}" type="#_x0000_t202" style="position:absolute;margin-left:100pt;margin-top:10pt;width:120pt;height:60pt;z-index:${n};visibility:${visible ? 'visible' : 'hidden'}" fillcolor="${fill}"${stroke ? ` strokecolor="${stroke}"` : ''} o:insetmode="auto"><v:fill color2="${fill}"/><v:textbox style="mso-direction-alt:auto"><div style="text-align:left"></div></v:textbox><x:ClientData ObjectType="Note"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>${anchor}</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>${row}</x:Row><x:Column>${column}</x:Column>${visible ? '<x:Visible/>' : ''}</x:ClientData></v:shape>`
  const shapes = [
    shape(1, 1, 1, '3, 10, 1, 4, 5, 20, 5, 6', true, '#dbe8f5', '#c00000'),
    ...plain.map(([, row, column], i) => shape(i + 2, row, column, `${column + 1}, 15, ${row}, 2, ${column + 3}, 15, ${row + 4}, 16`, false, '#ffffe1', '')),
  ].join('')
  return storedZip([
    ['[Content_Types].xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/comments1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml"/></Types>`],
    ['_rels/.rels', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="${pkg}"><Relationship Id="rId1" Type="${rels}/officeDocument" Target="xl/workbook.xml"/></Relationships>`],
    ['xl/workbook.xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="${main}" xmlns:r="${rels}"><sheets><sheet name="Review" sheetId="1" r:id="rId1"/></sheets></workbook>`],
    ['xl/_rels/workbook.xml.rels', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="${pkg}"><Relationship Id="rId1" Type="${rels}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>`],
    ['xl/worksheets/sheet1.xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="${main}" xmlns:r="${rels}"><sheetData><row r="2"><c r="B2"><v>120</v></c></row></sheetData><legacyDrawing r:id="rId2"/></worksheet>`],
    ['xl/worksheets/_rels/sheet1.xml.rels', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="${pkg}"><Relationship Id="rId1" Type="${rels}/comments" Target="../comments1.xml"/><Relationship Id="rId2" Type="${rels}/vmlDrawing" Target="../drawings/vmlDrawing1.vml"/></Relationships>`],
    ['xl/comments1.xml', `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><comments xmlns="${main}"><authors><author>Cy Park</author><author>Edge</author></authors><commentList>${comments}</commentList></comments>`],
    ['xl/drawings/vmlDrawing1.vml', `<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel"><o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="1"/></o:shapelayout><v:shapetype id="_x0000_t202" coordsize="21600,21600" o:spt="202" path="m,l,21600r21600,l21600,xe"><v:stroke joinstyle="miter"/><v:path gradientshapeok="t" o:connecttype="rect"/></v:shapetype>${shapes}</xml>`],
  ])
}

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
    const { page, kit, errors, until, markers, threads, thread } = await open('role=editor&comments=0&kdm-state=0', seed)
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

  // A note whose file places its box: drawn over the columns and rows its anchor names, with the
  // file's fill, border and runs. The plain notes' markers (each at its cell's top-right corner)
  // say where columns D, E and F and rows 2 and 6 begin on the canvas.
  {
    const placed = { file: placedNoteWorkbook().toString('base64'), version: '1', snapshot: '', blobs: '', threads: [] }
    const { page, kit, errors, until, run, markers, thread } = await open('role=editor&comments=0&kdm-state=0', placed)
    await until(async () => (await markers.count()) === 5)
    const placedNote = (await thread('B2'))?.id
    const box = kit.locator(`[data-testid="sheet-note-box"][data-thread="${placedNote}"]`)
    await until(async () => (await box.count()) === 1)
    const px = (value) => Number.parseFloat(value ?? '')
    // The canvas point a marker stands for: its cell's top-right corner (the target hangs left of it).
    const corner = async (cell) => {
      const at = await kit.locator(`[data-testid="sheet-comment-marker"][data-thread="${(await thread(cell))?.id}"]`).evaluate((el) => [el.style.left, el.style.top])
      return { x: px(at[0]) + 16, y: px(at[1]) }
    }
    const rect = async () => {
      const r = await box.evaluate((el) => [el.style.left, el.style.top, el.style.width, el.style.height])
      return r.map(px)
    }
    const near = (a, b) => a.length === b.length && a.every((v, i) => Math.abs(v - b[i]) < 0.6)
    const [d, e, f, row2, row6] = [(await corner('C9')).x, (await corner('D9')).x, (await corner('E9')).x, (await corner('B2')).y, (await corner('A6')).y]
    const want = [d + 10, row2 + 4, f + 20 - (d + 10), row6 + 6 - (row2 + 4)]
    const got = await rect()
    step('a note placed by its file is drawn over the columns and rows its anchor names', near(got, want) && (await box.getAttribute('data-placed')) === 'file', `${JSON.stringify(got)} vs ${JSON.stringify(want)}`)
    const look = await box.evaluate((el) => {
      const style = getComputedStyle(el)
      const spans = [...el.querySelectorAll('span')].map((span) => {
        const s = getComputedStyle(span)
        return { text: span.textContent, weight: s.fontWeight, slant: s.fontStyle, color: s.color, family: s.fontFamily }
      })
      return { fill: style.backgroundColor, border: style.borderTopColor, text: el.textContent, spans }
    })
    step('with the file\'s fill and border', look.fill === 'rgb(219, 232, 245)' && look.border === 'rgb(192, 0, 0)', JSON.stringify(look))
    const [writer, , stressed] = look.spans
    step(
      'and its text in the file\'s runs',
      look.text === 'Cy Park:\nThe total leaves out returns' && look.spans.length === 3 && Number(writer?.weight) >= 700 && writer?.color === 'rgb(31, 56, 100)' && stressed?.slant === 'italic' && stressed?.color === 'rgb(176, 0, 32)' && /Arial/.test(writer?.family ?? ''),
      JSON.stringify(look.spans),
    )
    // Column E hidden: the box narrows by its width.
    await run('column.hide', { cols: 'E' })
    await until(async () => Math.abs((await rect())[2] - (want[2] - (f - e))) < 0.6)
    const narrowed = await rect()
    step('a hidden column inside the box narrows it by its width', Math.abs(narrowed[2] - (want[2] - (f - e))) < 0.6 && Math.abs(narrowed[0] - want[0]) < 0.6, `${JSON.stringify(narrowed)}, column E ${f - e} px`)
    await run('column.show', { cols: 'E' })
    // A row inserted above: the note is on B3 and its box goes down with it.
    await run('row.insert', { rows: '1:1' })
    // The note is on B3 now (a note the file gave no id is named by its place, so its id follows it).
    await until(async () => (await thread('B3')) != null)
    const moved = kit.locator(`[data-testid="sheet-note-box"][data-thread="${(await thread('B3'))?.id}"]`)
    await until(async () => (await moved.count()) === 1)
    const top = px(await moved.evaluate((el) => el.style.top))
    const row3 = (await corner('B3')).y
    step('a row inserted above moves the box with its cell', Math.abs(top - (row3 + 4)) < 0.6 && top > want[1], `top ${top}, the note's row at ${row3}`)
    step('no page errors (placed note)', errors.length === 0, errors.join(' | '))
    await page.context().close()
  }
  {
    // A .csv takes no comment (owner 2026-12-18): New Comment is off in the ribbon and on the
    // cell's menu, the comments panel's New Comment says why, and the comment commands are refused.
    const { page, kit, errors, until, run, select, threads } = await open('role=editor&comments=0&file=csv')
    await kit.getByTestId('ribbon-tab-review').click()
    await select('A2')
    const ribbonNew = kit.getByTestId('sheet-cmd-comment.add')
    step('CSV: New Comment is off in the ribbon', await until(() => ribbonNew.isDisabled()))
    await kit.getByTestId('sheet-comments').click()
    const emptyNew = kit.getByTestId('sheet-comments-panel-empty-new')
    await until(() => emptyNew.isVisible())
    await emptyNew.click()
    const note = kit.locator('.kui-toast').filter({ hasText: "The CSV format doesn't support comments" })
    step('CSV: the panel\'s New Comment says the format takes no comment', await until(() => note.first().isVisible()))
    step('CSV: no new thread field opens', (await kit.getByTestId('sheet-comments-panel-composer-input').count()) === 0)
    const refused = await run('comment.add', { cell: 'A2', body: 'Due monthly' })
    step('CSV: comment.add is refused, naming the format', /CSV format doesn't support comments/.test(JSON.stringify(refused)), JSON.stringify(refused))
    step('CSV: comment.list is empty', (await threads()).length === 0 && Array.isArray(await run('comment.list', {})), JSON.stringify(await run('comment.list', {})))
    step('no page errors (csv)', errors.length === 0, errors.join(' | '))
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
