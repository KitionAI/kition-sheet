// A picture pasted or dropped on the grid, in a real browser through the development host:
// node tests/paste-picture.mjs [chromium|webkit]
// Image bytes on the clipboard (a screenshot), a web page's <img> with a data: source, an image
// file dropped on the grid and an image on the system clipboard pasted from the Home tab each go in
// at the selected cell, their bytes in the host's asset store, and they are there after reopening.
// A host that keeps no assets says the picture cannot be added and adds nothing.
import assert from 'node:assert/strict'
import { tmpdir } from 'node:os'
import { inflateRawSync } from 'node:zlib'
import { join } from 'node:path'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
if (which === 'chromium') await context.grantPermissions(['clipboard-read', 'clipboard-write'], { origin })
const page = await context.newPage()
const kit = page.frameLocator('#kit')
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
const run = (command, params = {}) => page.evaluate(async ({ command, params }) => (await window.devHost.connection().ai.run([{ command, params }], false)).completed[0].result, { command, params })
// The saved file is read as the host (`origin: 'system'`): file.saveBytes is closed to an agent.
const host = (command, params = {}) => page.evaluate(async ({ command, params }) => (await window.devHost.connection().ai.run([{ command, params }], false, { origin: 'system' })).completed[0].result, { command, params })
const until = async (check, message) => {
  for (let n = 0; n < 50; n += 1) { if (await check().catch(() => false)) return; await page.waitForTimeout(100) }
  assert.fail(typeof message === 'function' ? await message() : message)
}
const pictures = async () => (await run('file.inspect', {})).sheets[0].images
// The cells the pictures of the saved .xlsx are anchored at (its drawing part's <xdr:pic> anchors).
const part = (zip, name) => {
  const end = zip.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]))
  let at = zip.readUInt32LE(end + 16)
  for (let n = zip.readUInt16LE(end + 10); n > 0; n -= 1) {
    const length = zip.readUInt16LE(at + 28)
    if (zip.toString('utf8', at + 46, at + 46 + length) === name) {
      const local = zip.readUInt32LE(at + 42)
      const data = zip.subarray(local + 30 + zip.readUInt16LE(local + 26) + zip.readUInt16LE(local + 28)).subarray(0, zip.readUInt32LE(at + 20))
      return (zip.readUInt16LE(at + 10) === 8 ? inflateRawSync(data) : data).toString('utf8')
    }
    at += 46 + length + zip.readUInt16LE(at + 30) + zip.readUInt16LE(at + 32)
  }
  return ''
}
const anchors = (xlsx) =>
  [...part(Buffer.from(xlsx, 'base64'), 'xl/drawings/drawing1.xml').matchAll(/<xdr:(oneCellAnchor|twoCellAnchor|absoluteAnchor)\b[\s\S]*?<\/xdr:\1>/g)]
    .filter((m) => m[0].includes('<xdr:pic>'))
    .map((m) => {
      const from = /<xdr:from>\s*<xdr:col>(\d+)<\/xdr:col>[\s\S]*?<xdr:row>(\d+)<\/xdr:row>/.exec(m[0])
      return from ? `${String.fromCharCode(65 + Number(from[1]))}${Number(from[2]) + 1}` : '?'
    })
const open = async (query = '') => {
  await page.goto(`${origin}/dev.html?modes=classic&locale=en-US${query}`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  await page.waitForTimeout(500)
}
const select = async (cell) => {
  await kit.getByTestId('sheet-name-box').fill(cell)
  await page.keyboard.press('Enter')
  await until(async () => (await kit.getByTestId('sheet-status').textContent())?.endsWith(`· ${cell}`), `${cell} is selected`)
}
// A 3×2 PNG drawn in the kit's page, as base64.
const png = () =>
  kit.locator('body').evaluate(async () => {
    const canvas = document.createElement('canvas')
    canvas.width = 3
    canvas.height = 2
    const g = canvas.getContext('2d')
    g.fillStyle = '#c02020'
    g.fillRect(0, 0, 3, 2)
    return canvas.toDataURL('image/png').split(',')[1]
  })
// A paste (or a drop on the grid) carrying `data`, as the browser sends it to the focused grid.
const send = (kind, data) =>
  kit.locator('body').evaluate((body, { kind, data }) => {
    const transfer = new DataTransfer()
    if (data.png) {
      const bytes = Uint8Array.from(atob(data.png), (c) => c.charCodeAt(0))
      transfer.items.add(new File([bytes], 'image.png', { type: 'image/png' }))
    }
    if (data.html) transfer.setData('text/html', data.html)
    if (kind === 'paste' || kind === 'pasteOnBody') {
      // pasteOnBody: Kition Desktop's Edit > Paste goes to whatever has focus, not always the sink.
      const sink = kind === 'paste' ? document.querySelector('.kui-text-sink') : document.body
      if (kind === 'paste') sink.focus()
      else document.activeElement?.blur?.()
      const event = new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: transfer })
      if (!event.clipboardData) Object.defineProperty(event, 'clipboardData', { value: transfer })
      sink.dispatchEvent(event)
    } else {
      const canvas = document.querySelector('.kui-canvas canvas') ?? document.querySelector('.kui-canvas')
      const box = canvas.getBoundingClientRect()
      const at = { bubbles: true, cancelable: true, clientX: box.left + 300, clientY: box.top + 300 }
      const over = new DragEvent('dragover', at)
      Object.defineProperty(over, 'dataTransfer', { value: transfer })
      canvas.dispatchEvent(over)
      const drop = new DragEvent('drop', at)
      Object.defineProperty(drop, 'dataTransfer', { value: transfer })
      canvas.dispatchEvent(drop)
    }
  }, { kind, data })

try {
  await open()
  const data = await png()
  const before = await pictures()
  const stored = (await page.evaluate(() => window.devHost.assets())).length

  await select('B12')
  await send('paste', { png: data })
  await until(async () => (await pictures()) === before + 1, 'a pasted screenshot goes in')
  await until(async () => (await page.evaluate(() => window.devHost.assets())).length === stored + 1, 'its bytes are in the host asset store')
  console.log('PASS image bytes pasted go in at the selected cell, into the asset store')

  await select('D14')
  await send('paste', { html: `<html><body><img src="data:image/png;base64,${data}" alt="red"></body></html>` })
  await until(async () => (await pictures()) === before + 2, 'a pasted <img> with a data: source goes in')
  console.log('PASS a web page image (data: source) pasted goes in')

  await select('F16')
  await send('drop', { png: data })
  await until(async () => (await pictures()) === before + 3, 'a dropped image file goes in')
  console.log('PASS an image file dropped on the grid goes in')

  // Focus not in the grid's text sink (Desktop's menu paste reaches the focused element).
  await select('J20')
  await send('pasteOnBody', { png: data })
  await until(async () => (await pictures()) === before + 4, 'an image pasted while the grid sink has no focus goes in')
  console.log('PASS an image pasted with the focus outside the grid sink goes in')
  // Cmd/Ctrl+V on a focused button sends the paste to the grid sink.
  await kit.getByTestId('ribbon-tab-home').focus()
  await page.keyboard.press('ControlOrMeta+V')
  assert.ok(await kit.locator('body').evaluate(() => document.activeElement?.classList.contains('kui-text-sink') === true), 'Cmd+V on a button moves the focus to the grid sink')
  console.log('PASS Cmd+V outside the grid pastes into the grid')

  // The system clipboard's image, pasted from the Home tab's Paste (Chromium lets a test write it).
  if (which === 'chromium') {
    await select('H18')
    await kit.locator('body').evaluate(async (_, data) => {
      const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': new Blob([bytes], { type: 'image/png' }) })])
    }, data)
    await kit.getByTestId('ribbon-tab-home').click()
    await kit.getByTestId('sheet-paste').click()
    await kit.getByTestId('sheet-paste-text').click()
    await until(async () => (await pictures()) === before + 5, 'the clipboard image pasted from Home goes in')
    console.log('PASS an image on the system clipboard pasted from Home goes in')
  }

  const count = await pictures()
  const { base64 } = await host('file.saveBytes', { format: 'xlsx' })
  const cells = anchors(base64)
  for (const cell of which === 'chromium' ? ['B12', 'D14', 'F16', 'J20', 'H18'] : ['B12', 'D14', 'F16', 'J20']) assert.ok(cells.includes(cell), `a picture at ${cell}, the cell selected: ${cells}`)
  await page.evaluate(async (data) => {
    const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
    await window.devHost.open('Pictures.xlsx', bytes.buffer)
  }, base64)
  await until(async () => (await pictures()) === count, 'the pictures are there after reopening')
  console.log('PASS the pictures reopen')

  await open('&assets=0')
  const none = await pictures()
  await select('B12')
  await send('paste', { png: data })
  await until(async () => (await page.locator('#kit').contentFrame().getByText(/Pictures cannot be added here/).count()) > 0 || (await page.locator('body').getByText(/Pictures cannot be added here/).count()) > 0, 'a host without assets says the picture cannot be added')
  assert.equal(await pictures(), none, 'and adds nothing')
  assert.deepEqual(errors, [])
  console.log('PASS a host without assets says so and adds nothing')
} catch (error) {
  // Outside the repository: its asset check counts every untracked file.
  const shot = join(tmpdir(), `kition-sheet-paste-picture-${which}-failure.png`)
  await page.screenshot({ path: shot })
  console.log(`screenshot: ${shot}`)
  throw error
} finally {
  await browser.close()
  await server.close()
}
