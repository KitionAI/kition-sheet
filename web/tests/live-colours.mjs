import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { open } from './hand/harness.mjs'

const e = await open({ query: 'locale=en-US&presence=1&leases=1' })
const peer = { principal: 'peer-ada', name: 'Ada', color: '#bd4776' }
const out = 'test-results/sheet.collab.live/peer-colours'
await mkdir(out, { recursive: true })
try {
  await e.frame().evaluate(() => {
    const post = MessagePort.prototype.postMessage
    window.cellGrants = []
    MessagePort.prototype.postMessage = function (message, ...rest) {
      if (message?.method === 'host/leaseAcquire') window.cellGrants.push(message.params.scope)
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
        const position = kind === 'caret' ? { caret: current.caret } : {}
        const selection = kind === 'selection' ? [current.caret.object] : []
        const held = { scope, holder: { principalId: peer.principal, name: peer.name, color: peer.color, self: false } }
        window.devHost.setPeers([{ ...peer, ...position, selection }], kind === 'lease' ? [held] : [])
      }, { peer, current, kind, scope })
      const mark = e.kit.locator('[data-mark="' + kind + '"]').first()
      await mark.waitFor({ state: 'visible' }).catch(async error => {
        // Report the engine's answer for this peer when a browser loses a mark.
        const debug = await e.frame().evaluate(async ({ id, scope }) => {
          const element = document.querySelector('[data-testid=kit-canvas-surface]')
          const key = Object.keys(element).find(name => name.startsWith('__reactFiber'))
          for (let fiber = element[key]; fiber; fiber = fiber.return) {
            const doc = fiber.memoizedProps?.doc
            if (doc?.invoke) return { places: await doc.invoke('collaborationPlaces', JSON.stringify([id, scope])), marks: [...document.querySelectorAll('[data-mark]')].map(m => m.dataset.mark) }
          }
        }, { id: current.caret.object, scope })
        throw new Error(scheme + ' ' + kind + ' ' + JSON.stringify({ current, debug, errors: e.errors }), { cause: error })
      })
      const cell = await e.cellPoint('B2', { fx: 0, fy: 0 })
      const end = await e.cellPoint('B2', { fx: 1, fy: 1 })
      const bounds = await mark.boundingBox()
      assert(bounds.x >= cell.x - 2 && bounds.x < end.x + 2 && bounds.y >= cell.y - 2 && bounds.y < end.y + 2, 'mark is in B2')
      const target = kind === 'caret' ? mark.locator('.kui-collaborator-flag') : mark
      if (kind === 'caret') assert.equal(await target.textContent(), peer.name)
      let clip = bounds
      if (kind === 'caret') {
        const flag = await target.boundingBox()
        const x = Math.floor(Math.min(bounds.x, flag.x))
        const y = Math.floor(Math.min(bounds.y, flag.y))
        clip = { x, y, width: Math.ceil(Math.max(bounds.x + bounds.width, flag.x + flag.width)) - x, height: Math.ceil(Math.max(bounds.y + bounds.height, flag.y + flag.height)) - y }
      }
      const png = await e.page.screenshot({ clip, path: out + '/' + e.which + '-' + scheme + '-' + kind + '.png' })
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
        await e.page.emulateMedia({ media: 'print' })
        assert(await mark.isHidden(), 'print media excludes the collaboration overlay')
        await e.page.emulateMedia({ media: 'screen' })
        await mark.waitFor({ state: 'visible' })
        await e.page.keyboard.press('F2')
        assert(await e.until(() => e.page.locator('#status').textContent().then(s => s.includes('Ada'))), 'the holder is named')
        assert.equal((await e.details()).editing, false)
        assert.equal(await e.value('B2'), original)
      }
    }
  }
  // The refused edit leaves the holder's cell alone. A second writer can still
  // enter and commit in a neighbouring cell while that very same grant is held.
  await e.click('C3')
  await e.page.keyboard.type('Other cell')
  await e.page.keyboard.press('Enter')
  assert(await e.until(async () => await e.value('C3') === 'Other cell'))
  assert.equal(await e.value('B2'), original)

  await e.page.evaluate(() => window.devHost.setPeers([], []))
  const { id } = await e.ask('drawing.insert', { geometry: { preset: 'rect' }, frame: { x: 225, y: 135, width: 90, height: 54 } })
  const drawing = async () => (await e.ask('drawing.describe', { ids: [id] })).objects[0].frame
  const frame = await drawing()
  const origin = await e.cellPoint('A1', { fx: 0, fy: 0 })
  // The frame is in points, the pointer in pixels (96 to the inch).
  const x = origin.x + ((frame.x + frame.width / 2) * 4) / 3
  const y = origin.y + ((frame.y + frame.height / 2) * 4) / 3
  await e.page.mouse.click(x, y)
  assert(await e.until(async () => Boolean((await e.details()).shape)), 'shape selected')
  const scopeOfShape = await e.frame().evaluate(() => window.cellGrants.findLast(scope => JSON.parse(scope).type === 'item'))
  assert(scopeOfShape, 'selecting the drawing for a gesture requests its object lease')
  for (const scheme of ['light', 'dark']) {
    await e.page.evaluate(({ scope, peer, scheme }) => {
      window.devHost.setScheme(scheme)
      window.devHost.setPeers([peer], [{ scope, holder: { principalId: peer.principal, name: peer.name, color: peer.color, self: false } }])
    }, { scope: scopeOfShape, peer: { ...peer, selection: [] }, scheme })
    const held = e.kit.locator('[data-mark="lease"]').first()
    await held.waitFor()
    await e.page.mouse.move(x, y)
    const flag = held.locator('.kui-collaborator-flag')
    assert.match(await flag.textContent(), /Ada/)
    await held.screenshot({ path: out + '/' + e.which + '-' + scheme + '-drawing.png' })
    await e.page.mouse.down()
    await e.page.mouse.move(x + 50, y + 30, { steps: 3 })
    await e.page.mouse.up()
    assert(await e.until(() => e.page.locator('#status').textContent().then(s => s.includes('Ada'))))
    assert.deepEqual(await drawing(), frame, 'refused drag preserves the held shape')
  }
} finally {
  await e.close()
}

// A viewer uses the same grid geometry and can select text in the formula field.
const viewer = await open({ query: 'locale=en-US&presence=1&leases=1&role=viewer' })
try {
  await viewer.click('B2')
  assert.equal((await viewer.details()).active, 'B2')
  const field = viewer.kit.getByTestId('sheet-formula')
  await field.focus()
  await field.evaluate(el => el.select())
  const length = [...await field.inputValue()].length
  assert(await viewer.until(() => viewer.page.evaluate(length => {
    const latest = window.devHost.presences.at(-1)
    return Boolean(latest?.caret) && (!length || latest?.textRange?.focus.offset === length)
  }, length)), 'a viewer shares the formula-field caret and selection')
  const presence = await viewer.page.evaluate(() => window.devHost.presences.at(-1))
  assert.equal(presence.caret.object, presence.selection[0])
  if (length) {
    assert.equal(presence.textRange.anchor.offset, 0)
    assert.equal(presence.textRange.focus.offset, length)
  }
  await viewer.page.evaluate(({ peer, presence }) => window.devHost.setPeers([{ ...peer, ...presence }]), { peer, presence })
  await viewer.kit.locator('[data-mark="caret"]').first().waitFor()
  assert.equal((await viewer.details()).editing, false)
} finally {
  await viewer.close()
}
