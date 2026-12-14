// The workbook's comment threads on the grid (Q3): the engine's anchor names a new thread, the
// threads are found on their cells and marked at their ranges' top-right corners, and a click
// target is placed only where the corner is in view and not under a pinned band.
import test from 'node:test'
import assert from 'node:assert/strict'
import { MARKER_TARGET, commentMarkers, hostAnchor, hostReference, markerTarget, ownPlaces, selectionAnchor, toScreen } from './commentAnchors.ts'

const anchor = (...ids) => ({ ids, label: 'Sheet1!B3' })
const thread = (id, extra = {}) => ({ source: 'file', id, anchor: anchor(`s-${id}`, 'r', 'c'), resolved: false, count: 1, ...extra })

test('asks the engine for the selection\'s anchor and refuses an empty one', async () => {
  const calls = []
  const run = async (command, params) => {
    calls.push([command, params])
    return JSON.stringify({ anchor: anchor('s1', 'r1', 'c1') })
  }
  assert.deepEqual(await selectionAnchor(run), anchor('s1', 'r1', 'c1'))
  assert.deepEqual(calls, [['editor.commentAnchor', {}]])
  await assert.rejects(selectionAnchor(async () => JSON.stringify({ anchor: { ids: [] } })))
  await assert.rejects(selectionAnchor(async () => 'not json'))
})

test('finds the workbook\'s threads by their cell, one place per anchor whatever the engine answers', async () => {
  let asked = null
  const run = async (command, params) => {
    asked = [command, params]
    return JSON.stringify({ places: [{ found: true, sheet: 'Sheet1', range: 'B3', active: true, area: { x: 110, y: 61, width: 64, height: 20 } }] })
  }
  const places = await ownPlaces(run, [{ ids: [], label: 'Sheet1!B3', page: 'Sheet1' }, { ids: [], label: 'Sheet2!A1' }])
  assert.deepEqual(asked, ['editor.commentPlaces', { anchors: [{ label: 'Sheet1!B3', page: 'Sheet1' }, { label: 'Sheet2!A1' }] }], 'by reference, without ids')
  assert.deepEqual(places, [{ found: true, sheet: 'Sheet1', range: 'B3', active: true, area: { x: 110, y: 61, width: 64, height: 20 } }, { found: false }])
  assert.deepEqual(await ownPlaces(async () => 'oops', [{ ids: [], label: 'Sheet1!B3' }]), [{ found: false }])
  assert.deepEqual(await ownPlaces(run, []), [], 'no anchors, no engine call')
})

test('marks open threads on the active sheet at their range\'s top-right corner', () => {
  const threads = [thread('t1', { count: 3 }), thread('t2', { resolved: true }), thread('t3'), thread('t4'), thread('t5')]
  const places = [
    { found: true, active: true, area: { x: 82.5, y: 45.75, width: 48, height: 15 } },
    { found: true, active: true, area: { x: 0, y: 0, width: 7.5, height: 7.5 } },
    { found: true, active: false, sheet: 'Other' },
    { found: false },
  ]
  assert.deepEqual(commentMarkers(threads, places), [{ source: 'file', id: 't1', x: 174, y: 61, count: 3 }])
})

test('places a marker\'s click target where the canvas draws its corner', () => {
  const view = { x: 0, y: 0, zoom: 1, width: 800, height: 600 }
  const pins = { left: 46, top: 21 }
  const marker = { source: 'file', id: 't1', x: 174, y: 61, count: 1 }
  assert.deepEqual(toScreen(view, pins, 174, 61), { x: 174, y: 61 })
  assert.deepEqual(markerTarget(view, pins, marker), { left: 174 - MARKER_TARGET, top: 61 })
  // Scrolled and zoomed: the corner moves with the cells.
  assert.deepEqual(markerTarget({ ...view, x: 20, y: 10, zoom: 2 }, pins, marker), { left: 308 - MARKER_TARGET, top: 102 })
  // Scrolled under the headings, or out of the canvas: no target.
  assert.equal(markerTarget({ ...view, y: 60 }, pins, marker), null)
  assert.equal(markerTarget({ ...view, x: 150 }, pins, marker), null)
  assert.equal(markerTarget({ ...view, width: 100 }, pins, marker), null)
})

test('host threads retain a native worksheet id, defaulting to name-only resolution for older anchors', () => {
  const sheet = { sheet: 'Sheet1', sheetId: 'sheet:1', selection: 'C3', active: 'C3', shapes: [] }
  const cell = hostAnchor(sheet)
  assert.deepEqual(cell, { ids: ['sheet:1'], page: 'Sheet1', label: 'Sheet1!C3' })
  assert.deepEqual(hostReference(cell), { sheetId: 'sheet:1', page: 'Sheet1', label: 'C3' })
  assert.deepEqual(hostReference({ page: 'Sheet1', label: 'Sheet1!C3' }), { page: 'Sheet1', label: 'C3' })
  const range = hostAnchor({ ...sheet, sheet: "June's review!", selection: 'A2:B3', active: 'A2' })
  assert.deepEqual(range, { ids: ['sheet:1'], page: "June's review!", label: "'June''s review!'!A2:B3" })
  assert.deepEqual(hostReference(range), { sheetId: 'sheet:1', page: "June's review!", label: 'A2:B3' })
  assert.equal(hostAnchor({ ...sheet, sheet: 'Data', selection: 'A1,B2:C4', active: 'B2' }).label, 'Data!B2')
  assert.equal(hostAnchor({ ...sheet, shapes: ['1'] }), null)
  assert.deepEqual(hostReference({ page: 'Data', label: 'Other!A1' }), {})
  assert.deepEqual(hostReference({ ids: ['unrelated'], page: 'Data', label: 'A1' }), {})
  assert.deepEqual(hostReference({ page: 'Data' }), {})
})

test('worksheet lookups keep indexes across batches and pass sheet ids separately from replica ids', async () => {
  const sizes = []
  const places = await ownPlaces(async (_, { anchors }) => {
    sizes.push(anchors.length)
    assert.ok(anchors.every(a => a.sheetId === 'sheet:2' && !a.ids))
    return JSON.stringify({ places: anchors.slice(0, 999).map(({ label }) => ({ found: true, range: label })) })
  }, Array.from({ length: 1002 }, (_, i) => hostReference({ page: 'Data', ids: ['sheet:2'], label: 'A' + (i + 1) })))
  assert.deepEqual(sizes, [1000, 2])
  assert.deepEqual(places.slice(-3), [{ found: false }, { found: true, range: 'A1001' }, { found: true, range: 'A1002' }])
})

test('hidden lines do not put a marker on their visible neighbour', () => {
  const area = { x: 50, y: 24, width: 50, height: 20 }
  const places = [{ ...area, width: 0 }, { ...area, height: 0 }].map(area => ({ found: true, active: true, area }))
  assert.deepEqual(commentMarkers([thread('a'), thread('b')], places), [])
})
