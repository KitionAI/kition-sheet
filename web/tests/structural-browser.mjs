import assert from 'node:assert/strict'
import { open } from './hand/harness.mjs'

const e = await open({ query: 'locale=en-US&live=1&replica=1&presence=1&leases=1' })
try {
  await e.ask('cell.set', { cell: 'D8', input: 'saved' })
  await e.page.evaluate(async () => {
    const host = window.devHost
    const initial = await host.connection().live.export()
    const seq = initial.changes.byteLength ? await host.submitLive(0, null, initial) : 0
    window.agreed = seq
    await host.connection().save()
    const path = [...host.files.keys()].find(p => p.endsWith('.xlsx'))
    const { snapshot, blobs } = host.history.replica(path)
    const { default: init, SheetDocument } = await import('/engine/kition_sheet_kit.js')
    await init()
    const peer = SheetDocument.openWithReplica(path, new Uint8Array(), new Uint8Array(snapshot), new Uint8Array(blobs))
    peer.startLive(BigInt(seq))
    peer.execute('row.insert', JSON.stringify({ rows: '3' }))
    const batch = peer.exportLiveBatch?.() ?? { changes: peer.exportLive() }
    window.peerBatch = { ...batch, changes: batch.changes.buffer, blobs: peer.blobs().buffer }
    window.peerSheet = JSON.parse(peer.collaborationScope('{"kind":"edit"}')).sheet
    peer.free()
  })
  await e.click('D8')
  await e.page.keyboard.type('draft')
  const sink = e.kit.locator('textarea.kui-text-sink')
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
  assert(await e.until(async () => (await e.details()).preedit?.text === 'ni'))
  const before = await e.details()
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
  const d8 = await e.cellPoint('D8'), d9 = await e.cellPoint('D9')
  assert(await e.until(async () => Math.abs((await sink.boundingBox()).y - bounds.y - (d9.y - d8.y)) < 2), 'the composing input moves down one row')
  const peerCell = await e.cellPoint('B9', { fx: 0, fy: 0 })
  const mark = e.kit.locator('[data-mark="lease"]').first()
  assert(await e.until(async () => Math.abs((await mark.boundingBox()).y - peerCell.y) < 2), 'the painted peer lease is on row 9')
  await sink.evaluate(el => el.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: '' })))
  await e.page.keyboard.press('Escape')
  assert(await e.until(async () => !(await e.details()).editing))
  const held = await e.page.evaluate(() => {
    const lease = { scope: JSON.stringify({ cols: [1, 2], rows: [1, 2], sheet: window.peerSheet, type: 'range' }),
      holder: { principalId: 'ada', name: 'Ada', color: '#bd4776', self: false } }
    window.devHost.setPeers([], [lease])
    return lease
  })
  for (const [command, params, refused] of [
    ['row.insert', { rows: '10' }, false], ['row.insert', { rows: '2' }, true],
    ['data.sort', { range: 'C4:D7' }, false], ['data.sort', { range: 'A1:C4' }, true],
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
