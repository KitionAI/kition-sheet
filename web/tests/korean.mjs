// Korean in a cell in a real browser, through the development host: node tests/korean.mjs [chromium|webkit]
// The editor gives the engine Nanum Gothic once a cell has Korean text: two Korean
// words of one length then draw differently (until the font came they take the same room). Needs the
// engine and fonts built into public/ (pnpm run engine). Run it with no HTTP proxy set.
import { readFileSync } from 'node:fs'
import { startGate } from './gate-harness.mjs'

const NANUM = JSON.parse(readFileSync(new URL('../../resources.lock.json', import.meta.url), 'utf8')).files.find((file) => file.path.endsWith('/NanumGothic-Regular.ttf'))

const h = await startGate({ prefix: 'KOREAN-' })
const { page, step, section, until, exec, signature, openEditor } = h

// The font is held back until the words were drawn without it.
let release = () => {}
const held = new Promise((resolve) => {
  release = resolve
})
const served = []
await page.context().route(`**/resources/fonts/${NANUM.sha256}.ttf`, async (route) => {
  await held
  await route.continue()
})
page.context().on('response', (response) => {
  if (response.url().endsWith(`/resources/fonts/${NANUM.sha256}.ttf`)) served.push(response.status())
})

/** The grid with `text` in B2, once it stopped changing. */
const shown = async (text) => {
  await exec('cell.set', { cell: 'B2', input: text })
  let last = ''
  await until(async () => {
    const now = await signature()
    const still = now === last
    last = now
    await page.waitForTimeout(200)
    return still
  })
  return last
}

await section('KOREAN-C1', async () => {
  await openEditor('')
  const chinese = await shown('你好')
  const [boxes, others] = [await shown('한국어'), await shown('나라말')]
  step('C1: without the font every syllable is drawn alike', boxes === others)
  release()
  step('C1: the word on the screen is drawn again once the font came', await until(async () => (await signature()) !== others))
  step('C1: the editor serves the font', served.length > 0 && served.every((status) => status === 200 || status === 304), JSON.stringify(served))
  const [word, other] = [await shown('한국어'), await shown('나라말')]
  step('C1: two Korean words of one length draw their own glyphs', word !== other && word !== boxes)
  step('C1: Chinese keeps its font', (await shown('你好')) === chinese)
})

await h.finish()
