// File › Export › in a real browser, through the development host: node tests/export.mjs [chromium|webkit]
// The editor frame's export dialog (KitCommon CM-F): the engine writes the file's bytes and the host
// writes them as a new file (`host/write` mode `export`): the editor says it exported only when the
// host answers, names the file the host wrote, and shows the host's error in the dialog when it
// refuses. The agent's export command answers the same bytes. A `.ksheet` is exported as an Excel
// workbook there too (regressions/issue-export-ksheet-as-xlsx): the command the dialog asks, the
// bytes it writes, and what it shows when the engine writes no file.
import { readFile } from 'node:fs/promises'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
// The engine runs in a worker of the editor's page. Every `file.export` that the page asks is
// written down with its answer (`exportsAsked`); while `exportAnswer` is set, the page gets that
// answer in place of the engine's.
await context.addInitScript(() => {
  window.exportsAsked = []
  window.exportAnswer = null
  const post = Worker.prototype.postMessage
  Worker.prototype.postMessage = function (message, ...rest) {
    const { id, request } = message ?? {}
    if (request?.method !== 'execute' || request.command !== 'file.export') return post.call(this, message, ...rest)
    const asked = { command: request.command, params: request.params, answer: null }
    window.exportsAsked.push(asked)
    if (window.exportAnswer) {
      const data = { id, ...window.exportAnswer }
      queueMicrotask(() => this.onmessage?.({ data }))
      return undefined
    }
    this.addEventListener('message', ({ data }) => {
      if (data?.id === id && data.ok) asked.answer = JSON.parse(data.value.result)
    })
    return post.call(this, message, ...rest)
  }
})
const page = await context.newPage()
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 150) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const names = () => page.evaluate(() => [...window.devHost.files.keys()])
// A workspace file's bytes as Latin-1 text, or null while it is not there.
const text = (name) => page.evaluate((file) => {
  const found = window.devHost.files.get(file)
  return found ? new TextDecoder('latin1').decode(found.bytes) : null
}, name)

try {
  await page.goto(`${origin}/dev.html?modes=classic&locale=en-US`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  const kit = page.frameLocator('#kit')
  const toasts = (level) => kit.locator(`.kui-toast[data-level=${level}]`).allTextContents().then((all) => all.join(' | '))
  await page.waitForTimeout(1000)
  const run = (command, params) => page.evaluate(async ([id, values]) => (await window.devHost.connection().ai.run([{ command: id, params: values }], false)).completed[0].result, [command, params])
  // The file the next export adds to the workspace: the export dialog (File › Export › More Export
  // Options…), its format and scope, then Export.
  const dialog = (part = '') => kit.getByTestId(`sheet-export-dialog${part ? `-${part}` : ''}`)
  const openExport = async () => {
    if (!(await kit.getByTestId('sheet-file-export-menu').isVisible())) await kit.getByTestId('ribbon-tab-File').click()
    await kit.getByTestId('sheet-file-export-menu').hover()
    await kit.getByTestId('sheet-file-export-more').click()
  }
  const exported = async (format, scope = null) => {
    const before = new Set(await names())
    await openExport()
    await until(() => dialog().isVisible())
    await dialog(`format-${format}`).click()
    if (scope) await dialog(`scope-${scope}`).click()
    await dialog('export').click()
    let added = null
    await until(async () => {
      added = (await names()).find((name) => !before.has(name) && name.endsWith(`.${format}`)) ?? null
      return added != null || (await dialog('error').count()) > 0
    })
    return added
  }

  await kit.getByTestId('ribbon-tab-File').click()
  step('the File menu offers Export ›', (await kit.getByTestId('sheet-file-export-menu').count()) === 1)
  await openExport()
  await until(() => dialog().isVisible())
  const offered = await Promise.all(['pdf', 'csv', 'html', 'png', 'xltx'].map((format) => dialog(`format-${format}`).count()))
  step('the export dialog offers PDF, CSV and web page exports', offered.every((count) => count === 1), JSON.stringify(offered))
  await dialog('cancel').click()
  await until(async () => (await dialog().count()) === 0)

  const pdf = await exported('pdf', 'workbook')
  step('Export as PDF writes Sample.pdf through the host', pdf === 'Sample.pdf' && (await text(pdf)).startsWith('%PDF-'), `${pdf} ${await toasts('error')} files ${await names()}`)
  await until(async () => (await toasts('success')).includes('Sample.pdf'))
  step('says it exported, naming the file the host wrote', (await toasts('success')).includes('Sample.pdf'), await toasts('success'))

  const a1 = (await run('cell.get', { cell: 'A1' })).input
  const csv = await exported('csv')
  step('Export as CSV writes the active sheet through the host', csv?.startsWith('Sample') && (await text(csv))?.startsWith(a1), `${csv}: ${(await text(csv))?.slice(0, 40)} ${await toasts('error')}`)
  const html = await exported('html')
  step('Export as Web Page writes the active sheet through the host', html?.startsWith('Sample') && (await text(html))?.includes('<table'), `${html} ${await toasts('error')}`)

  // A second PDF: the host never replaces a file, and the editor names the one it chose.
  const again = await exported('pdf', 'workbook')
  await until(async () => (await toasts('success')).includes('Sample 2.pdf'))
  step('a second export is the new file the host names', again === 'Sample 2.pdf' && (await toasts('success')).includes('Sample 2.pdf'), `${again} ${await toasts('success')}`)

  // The typed stem follows a format change. CSV's byte-order mark must stay out of the template command.
  await openExport()
  await dialog('format-csv').click()
  await dialog('field-bom').check()
  await dialog('file-name').fill('Quarterly review')
  await dialog('format-xltx').click()
  step('changing format keeps the typed stem', await dialog('file-name').inputValue() === 'Quarterly review')
  const requests = await page.evaluate(() => window.devHost.exportNames.length)
  await dialog('export').click()
  await until(async () => (await names()).includes('Quarterly review.xltx'))
  const requested = await page.evaluate((start) => window.devHost.exportNames.slice(start), requests)
  step('the host receives the typed name with the template extension', requested.length === 1 && requested[0] === 'Quarterly review.xltx', JSON.stringify(requested))
  step('the named template is written', (await text('Quarterly review.xltx'))?.startsWith('PK') === true)

  // The host refuses the write: the dialog shows its error, keeps its values and claims nothing.
  await page.evaluate(() => {
    window.devHost.files.set = () => {
      throw new Error('the workspace disk is full')
    }
  })
  const before = (await names()).length
  await exported('csv')
  await until(async () => ((await dialog('error').count()) > 0 ? await dialog('error').innerText() : '').includes('the workspace disk is full'))
  step('the host\'s refusal shows as the export\'s error', ((await dialog('error').count()) > 0 ? await dialog('error').innerText() : '').includes('the workspace disk is full'), await toasts('error'))
  step('and no file is written', (await names()).length === before)
  await dialog('cancel').click()
  await page.evaluate(() => {
    delete window.devHost.files.set
  })

  // The agent's export (kit.json `agent.export`): the open editor runs the engine's command, which
  // answers the file for the host to write.
  const agent = await run('file.export', { format: 'pdf' })
  step('the agent\'s export command answers the PDF bytes', agent?.extension === 'pdf' && atob(agent.data.slice(0, 8)).startsWith('%PDF-'), JSON.stringify(agent).slice(0, 120))
  const changes = await page.evaluate(() => window.devHost.changes.filter((state) => state.dirty).length)
  step('exporting does not change the workbook', changes === 0, `${changes} dirty changes`)

  // A `.ksheet` as an Excel workbook, the same dialog.
  const plan = await readFile(new URL('../../conformance/basic.ksheet', import.meta.url))
  await page.evaluate((bytes) => window.devHost.open('Plan.ksheet', new Uint8Array(bytes).buffer), [...plan])
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes('Plan.ksheet open in '), null, { timeout: 60000 })
  await run('range.setValues', { range: 'A1', values: [['Kept in the copy']] })
  const inPage = (action, value = null) => kit.locator('body').evaluate(action, value)
  const bytesOf = (name) => page.evaluate((file) => [...new Uint8Array(window.devHost.files.get(file)?.bytes ?? new ArrayBuffer(0))], name)
  await inPage(() => {
    window.exportsAsked.length = 0
  })
  const xlsx = await exported('xlsx')
  const [asked, ...others] = await inPage(() => window.exportsAsked.map(({ command, params, answer }) => ({ command, params, data: answer?.data ?? null })))
  step('a .ksheet is exported as an Excel workbook by file.export', xlsx === 'Plan.xlsx' && others.length === 0 && asked?.command === 'file.export' && JSON.stringify(asked.params) === '{"format":"xlsx"}', `${xlsx} ${JSON.stringify(asked?.params)} ${await toasts('error')}`)
  const written = await bytesOf('Plan.xlsx')
  step('and the file has the bytes that the engine answered', written.length > 4 && String.fromCharCode(...written.slice(0, 2)) === 'PK' && Buffer.from(asked?.data ?? '', 'base64').equals(Buffer.from(written)), `${written.length} bytes`)

  // Bytes over 127 come through as they are.
  const answers = (result) => inPage((_body, text) => {
    window.exportAnswer = { ok: true, value: { result: text, info: null } }
  }, result === null ? null : JSON.stringify(result))
  await answers({ format: 'xlsx', data: Buffer.from([0x50, 0x4b, 3, 0xff]).toString('base64'), note: 'left out' })
  const few = await exported('xlsx')
  step('every byte of the answer is written as it is', JSON.stringify(await bytesOf(few)) === '[80,75,3,255]', `${few} ${JSON.stringify((await bytesOf(few)).slice(0, 8))}`)

  // The engine writes no file: the dialog says why, and nothing is written.
  const refused = async (what, says) => {
    const files = (await names()).length
    await exported('xlsx')
    const shown = (await dialog('error').count()) > 0 ? await dialog('error').innerText() : ''
    step(what, shown.includes(says) && (await names()).length === files, `${shown} ${(await names()).length - files} files`)
    await dialog('cancel').click()
    await until(async () => (await dialog().count()) === 0)
  }
  await inPage(() => {
    window.exportAnswer = { ok: false, error: '1 pictures of this workbook have not arrived' }
  })
  await refused('a picture that has not arrived is shown as the reason, and no file is written', 'have not arrived')
  // `null`, not the text of one: the command answered nothing.
  await answers(null)
  await refused('a command that answers nothing did not run, and no file is written', 'did not run')
  await answers({ format: 'xlsx' })
  await refused('an answer without a file is an error, and no file is written', 'answered no file')
  await inPage(() => {
    window.exportAnswer = null
  })
  step('no page errors', errors.length === 0, errors.join(' | '))
} catch (error) {
  failures += 1
  console.log(`FAIL ${error.stack ?? error}`)
} finally {
  await browser.close()
  await server.close()
}
console.log(failures ? `${failures} failed (${which})` : `all passed (${which})`)
process.exit(failures ? 1 : 0)
