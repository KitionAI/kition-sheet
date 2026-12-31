// Korean in a cell in a real browser, through the development host: node tests/korean.mjs [chromium|webkit]
// The editor gives the engine Nanum Gothic once a cell has Korean text: two Korean
// words of one length then draw differently. Until the font came they are drawn with the font the browser
// has for them (engine contract E9c), so words that differ in one syllable draw differently too, and alike in
// a browser that has none. Needs the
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

/** Two words of one length, and between them words that differ from the first in one syllable each. */
const WORDS = ['한국어', '나국어', '한라어', '한국말', '나라말']

/**
 * Whether the browser has a font of its own with their syllables: a worker, where the editor draws them
 * meanwhile, then draws each unlike the others, in the size and the room the editor gives them.
 */
const hasKorean = () =>
  page.evaluate(async (syllables) => {
    const draw = (all) => {
      const on = typeof OffscreenCanvas === 'function' ? new OffscreenCanvas(144, 144).getContext('2d', { willReadFrequently: true }) : null
      if (!on) return false
      on.font = '400 96px "Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans CJK KR", sans-serif'
      const pictures = all.map((syllable) => {
        const box = on.measureText(syllable)
        // The editor leaves out what is larger than its room.
        if (box.actualBoundingBoxLeft >= 23 || box.actualBoundingBoxRight >= 119 || box.actualBoundingBoxAscent >= 107 || box.actualBoundingBoxDescent >= 35) return ''
        on.clearRect(0, 0, 144, 144)
        on.fillText(syllable, 24, 108)
        return on.getImageData(0, 0, 144, 144).data.join()
      })
      return new Set(pictures).size === all.length
    }
    const source = URL.createObjectURL(new Blob([`postMessage((${draw})(${JSON.stringify(syllables)}))`], { type: 'text/javascript' }))
    const worker = new Worker(source)
    try {
      return await new Promise((resolve) => {
        worker.onmessage = ({ data }) => resolve(data)
        worker.onerror = () => resolve(false)
      })
    } finally {
      worker.terminate()
      URL.revokeObjectURL(source)
    }
  }, [...new Set(WORDS.join(''))])

await section('KOREAN-C1', async () => {
  await openEditor('')
  const chinese = await shown('你好')
  const own = await hasKorean()
  let without = []
  /** Whether every picture is one of a word, and they are unlike (alike where the browser has no such font). */
  const right = () => !without.includes(chinese) && new Set(without).size === (own ? WORDS.length : 1)
  // The first word waits a moment for the font itself, so it may be read before it is drawn, or before the Chinese
  // is gone: then all are read again.
  for (let tries = 0; tries < 5 && !right(); tries += 1) {
    without = []
    for (const word of WORDS) without.push(await shown(word))
  }
  step(`C1: until the font came words that differ in one syllable are drawn ${own ? 'unlike' : 'alike'}`, right(), `${new Set(without).size} pictures of ${WORDS.length} words`)
  const [first, others] = [without[0], without.at(-1)]
  release()
  step('C1: the word on the screen is drawn again once the font came', await until(async () => (await signature()) !== others))
  step('C1: the editor serves the font', served.length > 0 && served.every((status) => status === 200 || status === 304), JSON.stringify(served))
  const [word, other] = [await shown('한국어'), await shown('나라말')]
  step('C1: two Korean words of one length draw their own glyphs', word !== other && word !== first)
  step('C1: Chinese keeps its font', (await shown('你好')) === chinese)
})

await h.finish()
