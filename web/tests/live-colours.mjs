import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { open } from './hand/harness.mjs'

const e = await open({ query: 'locale=en-US&presence=1&leases=1' })
const peer = { principal: 'peer-ada', name: 'Ada', color: '#bd4776' }
const out = '../target/gate/sheet.collab.live/peer-colours'
await mkdir(out, { recursive: true })
try {
  await e.frame().evaluate(() => {
    const post = MessagePort.prototype.postMessage
    window.cellGrants = []
    MessagePort.prototype.postMessage = function (message, ...rest) {
      if (message.method === 'host/leaseAcquire') window.cellGrants.push(message.params.scope)
      return post.call(this, message, ...rest)
    }
  })
  await e.click('B2')
  await e.page.keyboard.press('F2')
  assert(await e.until(() => e.page.evaluate(() => Boolean(window.devHost.presences.at(-1)?.caret))), 'opening B2 shares its text caret')
  const current = await e.page.evaluate(() => window.devHost.presences.at(-1))
  const scope = await e.frame().evaluate(() => window.cellGrants.at(-1))
  assert(scope, 'the first cell editor acquires the scope used by the second editor')
  const original = await e.value('B2')
  await e.page.keyboard.press('Escape')
  assert(await e.until(async () => !(await e.details()).editing))
  for (const scheme of ['light', 'dark']) {
    await e.page.evaluate(s => window.devHost.setScheme(s), scheme)
    for (const kind of ['caret', 'selection', 'lease']) {
      await e.page.evaluate(({ peer, current, kind, scope }) => {
        const caret = kind === 'caret' ? current.caret : undefined
        const selection = kind === 'selection' ? [current.caret.object] : []
        const held = { scope, holder: { principalId: peer.principal, name: peer.name, color: peer.color, self: false } }
        window.devHost.setPeers([{ ...peer, caret, selection }], kind === 'lease' ? [held] : [])
      }, { peer, current, kind, scope })
      const mark = e.kit.locator('[data-mark="' + kind + '"]').first()
      await mark.waitFor({ state: 'visible' })
      const cell = await e.cellPoint('B2', { fx: 0, fy: 0 })
      const end = await e.cellPoint('B2', { fx: 1, fy: 1 })
      const bounds = await mark.boundingBox()
      assert(bounds.x >= cell.x - 2 && bounds.x < end.x + 2 && bounds.y >= cell.y - 2 && bounds.y < end.y + 2, 'mark is in B2')
      const target = kind === 'caret' ? mark.locator('.kui-collaborator-flag') : mark
      if (kind === 'caret') assert.equal(await target.textContent(), peer.name)
      const png = await target.screenshot({ path: out + '/' + e.which + '-' + scheme + '-' + kind + '.png' })
      const count = await e.page.evaluate(async data => {
        const img = new Image()
        img.src = 'data:image/png;base64,' + data
        await img.decode()
        const canvas = document.createElement('canvas')
        canvas.width = img.width
        canvas.height = img.height
        const ctx = canvas.getContext('2d')
        ctx.drawImage(img, 0, 0)
        const pixels = ctx.getImageData(0, 0, img.width, img.height).data
        let matches = 0
        for (let i = 0; i < pixels.length; i += 4) {
          if (pixels[i] === 189 && pixels[i + 1] === 71 && pixels[i + 2] === 118) matches++
        }
        return matches
      }, png.toString('base64'))
      assert(count >= 4, scheme + ' ' + kind + ' screenshot contains the assigned colour')
      if (kind === 'lease') {
        await e.page.keyboard.press('F2')
        assert(await e.until(() => e.page.locator('#status').textContent().then(s => s.includes('Ada'))), 'the holder is named')
        assert.equal((await e.details()).editing, false)
        assert.equal(await e.value('B2'), original)
      }
    }
  }
} finally {
  await e.close()
}
