// Pictures in the grid, as a person sees them: one chosen with Insert › Picture is drawn where it was put, scrolls with
// its cells, stays under frozen rows as they do, and comes off with Undo; one whose bytes are not here yet has a frame
// with its description in its place, and appears by itself once they come.
// node tests/hand/pictures.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

/** The part of the grid's pixels round the page's point `{ x, y }` (21 × 21) that have about this colour. */
const filled = async (e, { x, y }, [r, g, b]) => {
  const kit = await e.page.locator('#kit').boundingBox()
  return e.frame().evaluate(([left, top, r, g, b]) => {
    // The grid, and what is drawn over it (the selection), each on a canvas of its own.
    const parts = [...document.querySelectorAll('canvas')].map((canvas) => {
      const box = canvas.getBoundingClientRect()
      const scale = canvas.width / box.width
      if (!(scale > 0) || box.left > left || box.top > top || box.right < left + 21 || box.bottom < top + 21) return 0
      const { data } = canvas.getContext('2d').getImageData(Math.round((left - box.left) * scale), Math.round((top - box.top) * scale), Math.round(21 * scale), Math.round(21 * scale))
      let like = 0
      for (let at = 0; at < data.length; at += 4) if (data[at + 3] && Math.abs(data[at] - r) < 12 && Math.abs(data[at + 1] - g) < 12 && Math.abs(data[at + 2] - b) < 12) like += 1
      return like / (data.length / 4)
    })
    return Math.max(0, ...parts)
  }, [x - kit.x - 10, y - kit.y - 10, r, g, b])
}
const RED = [192, 32, 32]
/** A picture of one red, as the host's file `name`. */
const file = (e, name) =>
  e.page.evaluate(async (name) => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 200, height: 120 })
    const pen = canvas.getContext('2d')
    pen.fillStyle = '#c02020'
    pen.fillRect(0, 0, 200, 120)
    const bytes = await (await new Promise((done) => canvas.toBlob(done, 'image/png'))).arrayBuffer()
    window.devHost.files.set(name, { bytes, version: 1 })
    return btoa(String.fromCharCode(...new Uint8Array(bytes)))
  }, name)
const shows = async (e, cell, colour, part, what) => {
  const at = await e.cellPoint(cell)
  assert(await e.until(async () => (await filled(e, at, colour)) >= part, 40), `${what}: ${await filled(e, at, colour)} of ${cell}`)
}
const lacks = async (e, cell, what) => {
  const at = await e.cellPoint(cell)
  assert(await e.until(async () => (await filled(e, at, RED)) === 0, 40), `${what}: ${await filled(e, at, RED)} of ${cell}`)
}

const list = [
  ['inserted', async (e) => {
    await file(e, 'Logo.png')
    await e.page.evaluate(() => window.devHost.scriptHostPick(() => 'Logo.png'))
    await e.click('B14')
    await e.kit.getByTestId('ribbon-tab-insert').click()
    await e.kit.locator('.kui-ribbon-body').getByRole('button', { name: /^Picture…?$/ }).click()
    await shows(e, 'C17', RED, 1, 'the picture is drawn')
    await lacks(e, 'F17', 'and nothing beside it')
    await e.kit.getByTestId('sheet-undo').click()
    await lacks(e, 'C17', 'Undo takes it off')
    await e.kit.getByTestId('sheet-redo').click()
    await shows(e, 'C17', RED, 1, 'Redo brings it back')
  }],
  ['frozen-rows', async (e) => {
    await e.agent([{ command: 'view.freezePanes', params: { cell: 'A4' } }])
    await e.click('H24')
    const before = await e.cellPoint('C17')
    await e.page.mouse.move(before.x, before.y)
    await e.page.mouse.wheel(0, 240)
    await e.until(async () => (await e.cellPoint('C17')).y < before.y - 100, 40)
    const at = await e.cellPoint('C17')
    assert(at.y < before.y - 100, `the view has moved (${before.y} to ${at.y})`)
    await shows(e, 'C18', RED, 1, 'the picture moved with its cells')
    await e.page.mouse.wheel(0, 400)
    await e.wait(300)
    for (const cell of ['B2', 'C2', 'D3']) await lacks(e, cell, 'it is under the frozen rows')
    await e.page.mouse.wheel(0, -2000)
    await e.agent([{ command: 'view.unfreezePanes', params: {} }])
    await e.until(async () => Math.abs((await e.cellPoint('C17')).y - before.y) < 2, 40)
  }],
  ['bytes-that-come-later', async (e) => {
    // Saved as a Kition Sheet file, which names its pictures, and opened while the store is slow to give them.
    await e.agent([{ command: 'image.insert', params: { base64: await file(e, 'Later.png'), mime: 'image/png', at: 'B14', altText: 'Shop front' } }])
    await shows(e, 'C17', RED, 1, 'the picture is drawn')
    await e.page.evaluate(() => {
      const { postMessage } = MessagePort.prototype
      const held = []
      // The answers that carry an asset wait for `giveAssets`.
      MessagePort.prototype.postMessage = function (message, ...rest) {
        if (message?.result?.asset && held) held.push(() => postMessage.call(this, message, ...rest))
        else postMessage.call(this, message, ...rest)
      }
      window.assetsHeld = () => held.length
      window.giveAssets = () => {
        MessagePort.prototype.postMessage = postMessage
        for (const give of held.splice(0)) give()
      }
    })
    await e.kit.getByTestId('ribbon-tab-File').click()
    await e.kit.getByRole('menuitem', { name: 'Save as Kition Sheet' }).click()
    const saved = () => e.page.evaluate(() => [...window.devHost.files.keys()].find((name) => name.endsWith('.ksheet')))
    assert(await e.until(async () => Boolean(await saved()), 60), 'the copy is written')
    await e.page.evaluate((name) => window.devHost.open(name, window.devHost.files.get(name).bytes), await saved())
    assert(await e.until(() => e.page.evaluate(() => window.assetsHeld() > 0), 100), 'the editor asks for the picture')
    await e.until(() => e.kit.getByTestId('sheet-strip').isVisible())
    const at = await e.cellPoint('C17')
    await shows(e, 'C17', [255, 255, 255], 0.6, 'a frame is in its place')
    assert.equal(await filled(e, at, RED), 0)
    await e.page.evaluate(() => window.giveAssets())
    // Nothing is pressed: it comes by itself.
    await shows(e, 'C17', RED, 1, 'the picture appears once its bytes are here')
  }],
]

await segments('pictures', list, async (which) => open({ which, width: 1500, height: 900 }))
