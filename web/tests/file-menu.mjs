// The File menu in a real browser, through the development host: node tests/file-menu.mjs [chromium|webkit]
// With a workbook open to edit, every row of the menu does something: no row is there that this
// editor has no command for (File › Options was, always grey).
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await (await browser.newContext({ viewport: { width: 1440, height: 900 } })).newPage()
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}

try {
  await page.goto(`${origin}/dev.html?modes=classic&locale=en-US`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  const kit = page.frameLocator('#kit')
  await page.waitForTimeout(1000)
  await kit.getByTestId('ribbon-tab-File').click()
  await kit.getByTestId('sheet-file-export-menu').waitFor()
  const rows = await kit.locator('[role=menu] [role^=menuitem]').evaluateAll((items) =>
    items.map((item) => ({ label: item.textContent.trim(), disabled: item.disabled === true || item.getAttribute('aria-disabled') === 'true' })),
  )
  step('the File menu lists its rows', rows.length > 1, JSON.stringify(rows.map((row) => row.label)))
  const grey = rows.filter((row) => row.disabled).map((row) => row.label)
  step('every row of the File menu can run', grey.length === 0, JSON.stringify(grey))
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
