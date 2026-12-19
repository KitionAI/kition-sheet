import assert from 'node:assert/strict'
import { open } from './hand/harness.mjs'

const e = await open({ query: 'locale=en-US&live=1&kdm-state=1&presence=1&leases=1' })
try {
  await e.ask('cell.set', { cell: 'D8', input: 'saved' })
  await e.page.evaluate(async () => {
    const host = window.devHost
    const initial = await host.connection().live.export()
    const seq = initial.changes.byteLength ? await host.submitLive(0, null, initial) : 0
    window.agreed = seq
    await host.connection().save()
    const path = [...host.files.keys()].find(p => p.endsWith('.xlsx'))
    const { snapshot, blobs } = host.history.kdmState(path)
    const { default: init, SheetDocument } = await import('/engine/kition_sheet_kit.js')
    await init()
    const peer = SheetDocument.openWithKdmState(path, new Uint8Array(), new Uint8Array(snapshot), new Uint8Array(blobs))
    peer.startLive(BigInt(seq))
    peer.execute('row.insert', JSON.stringify({ rows: '3' }))
    const batch = peer.exportLiveBatch?.() ?? { changes: peer.exportLive() }
    window.peerBatch = { ...batch, changes: batch.changes.buffer, blobs: peer.blobs().buffer }
    window.peerSheet = JSON.parse(peer.collaborationScope('{"kind":"edit"}')).sheet
    peer.free()
  })
  await e.frame().evaluate(() => {
    const send = MessagePort.prototype.postMessage
    window.released = []
    MessagePort.prototype.postMessage = function (message, ...rest) {
      if (message?.method === 'host/leaseRelease') window.released.push(message.params.scope)
      return send.call(this, message, ...rest)
    }
  })
  const d8 = await e.cellPoint('D8')
  const oldBottom = await e.cellPoint('D8', { fy: 1 })
  await e.click('D8')
  const sink = e.kit.locator('textarea.kui-text-sink')
  await sink.focus()
  await e.page.keyboard.type('draft')
  assert(await e.until(async () => (await e.details()).editText === 'draft'), 'keyboard input opens D8 and enters the draft')
  await sink.focus()
  await e.until(() => e.page.evaluate(() => Boolean(window.devHost.presences.at(-1)?.caret)))
  if (e.which === 'chromium') {
    const cdp = await e.page.context().newCDPSession(e.page)
    await cdp.send('Input.imeSetComposition', { text: 'ni', selectionStart: 1, selectionEnd: 1 })
  } else {
    await sink.evaluate(el => {
      for (const [type, data] of [['compositionstart', ''], ['compositionupdate', 'ni']]) {
        el.dispatchEvent(new CompositionEvent(type, { data, bubbles: true }))
      }
    })
  }
  assert(await e.until(async () => (await e.details()).preedit?.text === 'ni'),
    `${e.which} must start the composition on the open draft (focus ${await e.active()}, errors ${e.errors.join(', ')})`)
  const before = await e.details()
  assert(await e.until(async () => {
    const box = await sink.boundingBox()
    return Math.abs(box.y - d8.y) <= 2 * (oldBottom.y - d8.y)
  }), 'the composing input starts on D8')
  const bounds = await sink.boundingBox()
  const pre = await e.page.evaluate(() => window.devHost.presences.at(-1)?.caret?.offset)
  await e.page.evaluate(async () => {
    const scope = JSON.stringify({ cols: [1, 2], rows: [7, 8], sheet: window.peerSheet, type: 'range' })
    window.devHost.setPeers([], [{ scope, holder: { principalId: 'ada', name: 'Ada', color: '#bd4776', self: false } }])
    await window.devHost.submitLive(window.agreed, 'bob', window.peerBatch)
  })
  assert(await e.until(async () => (await e.details()).active === 'D9'), 'the editing cell follows the insertion')
  const after = await e.details()
  assert.equal(after.editText, 'draft')
  assert.deepEqual(after.preedit, before.preedit)
  assert.equal(await e.page.evaluate(() => window.devHost.presences.at(-1).caret.offset), pre)
  // The inserted row inherits row 2's height. Measure D9 in the received
  // layout, since the old D8 and D9 are separated by a different height.
  const d9 = await e.cellPoint('D9')
  const peerCell = await e.cellPoint('B9', { fx: 0, fy: 0 })
  assert(await e.until(async () => Math.abs((await sink.boundingBox()).y - bounds.y - (d9.y - d8.y)) < 2),
    JSON.stringify({ expected: 'the composing input moves down one row', before: bounds, after: await sink.boundingBox(), d8, d9, caretBefore: before.caretRect, caretAfter: after.caretRect, view: await e.canvasState() }))
  const mark = e.kit.locator('[data-mark="lease"]').first()
  assert(await e.until(async () => Math.abs((await mark.boundingBox()).y - peerCell.y) < 2), 'the painted peer lease is on row 9')
  if (e.which === 'chromium') {
    const cdp = await e.page.context().newCDPSession(e.page)
    await cdp.send('Input.imeSetComposition', { text: '', selectionStart: 0, selectionEnd: 0 })
  } else await sink.evaluate(el => el.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: '' })))
  assert(await e.until(async () => !(await e.details()).preedit))
  await e.page.keyboard.press('Escape')
  assert(await e.until(async () => !(await e.details()).editing))
  assert(await e.until(() => e.frame().evaluate(() => window.released.some(raw => {
    const scope = JSON.parse(raw)
    return scope.type === 'range' && String(scope.rows) === '8,9' && String(scope.cols) === '3,4'
  }))), 'ending the moved edit releases D9')
  const held = await e.page.evaluate(() => {
    const lease = { scope: JSON.stringify({ cols: [1, 2], rows: [1, 2], sheet: window.peerSheet, type: 'range' }),
      holder: { principalId: 'ada', name: 'Ada', color: '#bd4776', self: false } }
    window.devHost.setPeers([], [lease])
    return lease
  })
  for (const [command, params, refused] of [
    ['row.insert', { rows: '10' }, false], ['row.insert', { rows: '2' }, true],
    ['row.insert', { rows: '1' }, false], ['data.sort', { range: 'C4:D7' }, false], ['data.sort', { range: 'A1:C4' }, true],
    ['sheet.rename', { name: 'Other' }, true],
  ]) {
    const result = await e.page.evaluate(async ([command, params]) => {
      try { await window.devHost.connection().ai.run([{ command, params }], false); return null }
      catch (err) { return err.data }
    }, [command, params])
    if (refused) {
      assert.equal(result?.reason, 'held', command)
      assert.equal(result.holder.name, held.holder.name)
      assert.equal(result.holder.color, held.holder.color)
    } else assert.equal(result, null, command)
  }
} finally {
  await e.close()
}
