// The workbook's comment threads on the grid (Q3): the engine's anchor names a new thread, the
// threads are found on their cells and marked at their ranges' top-right corners, and a click
// target is placed only where the corner is in view and not under a pinned band.
import test from 'node:test'
import assert from 'node:assert/strict'
import { MARKER_TARGET, NOTE_BOX, commentMarkers, markerTarget, noteBoxRect, noteColor, noteRunStyle, noteShows, ownPlaces, selectionAnchor, toScreen } from './commentAnchors.ts'

const anchor = (...ids) => ({ ids, label: 'Sheet1!B3' })
const thread = (id, extra = {}) => ({ id, anchor: anchor(`s-${id}`, 'r', 'c'), resolved: false, count: 1, ...extra })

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
  assert.deepEqual(commentMarkers(threads, places), [{ thread: 't1', x: 174, y: 61, count: 3 }])
})

test('places a marker\'s click target where the canvas draws its corner', () => {
  const view = { x: 0, y: 0, zoom: 1, width: 800, height: 600 }
  const pins = { left: 46, top: 21 }
  const marker = { thread: 't1', x: 174, y: 61, count: 1 }
  assert.deepEqual(toScreen(view, pins, 174, 61), { x: 174, y: 61 })
  assert.deepEqual(markerTarget(view, pins, marker), { left: 174 - MARKER_TARGET, top: 61 })
  // Scrolled and zoomed: the corner moves with the cells.
  assert.deepEqual(markerTarget({ ...view, x: 20, y: 10, zoom: 2 }, pins, marker), { left: 308 - MARKER_TARGET, top: 102 })
  // Scrolled under the headings, or out of the canvas: no target.
  assert.equal(markerTarget({ ...view, y: 60 }, pins, marker), null)
  assert.equal(markerTarget({ ...view, x: 150 }, pins, marker), null)
  assert.equal(markerTarget({ ...view, width: 100 }, pins, marker), null)
})

test('a note shows by itself, with Show All Notes, or while its marker is hovered; its box is the note size beside the cell', () => {
  assert.equal(noteShows({ shown: true }, false, false), true)
  assert.equal(noteShows({ shown: false }, true, false), true)
  assert.equal(noteShows({ shown: false }, false, true), true)
  assert.equal(noteShows({ shown: false }, false, false), false)
  assert.equal(noteShows({}, false, false), false)
  // 108 x 59.25 pt in document pixels, to the right of the cell.
  assert.deepEqual([NOTE_BOX.width, NOTE_BOX.height], [144, 79])
  assert.ok(NOTE_BOX.dx > 0)
})

test('a note\'s box is where the file places it, scrolled, zoomed and under the pinned bands as the cells are', () => {
  const view = { x: 0, y: 0, zoom: 1, width: 800, height: 600 }
  const pins = { left: 46, top: 21 }
  const corner = { x: 174, y: 61 }
  // The file's rectangle, in points: 150 x 75 pt is 200 x 100 document pixels.
  const box = { x: 150, y: 30, width: 150, height: 75 }
  assert.deepEqual(noteBoxRect(view, pins, corner, box), { left: 200, top: 40, width: 200, height: 100, placed: true })
  // Scrolled and zoomed, it moves and scales with the cells.
  assert.deepEqual(noteBoxRect({ ...view, x: 20, y: 10, zoom: 2 }, pins, corner, box), { left: 360, top: 60, width: 400, height: 200, placed: true })
  // In the frozen panes (left of and above the pinned bands' end) it does not scroll.
  assert.deepEqual(noteBoxRect({ ...view, x: 100, y: 100, zoom: 1 }, { left: 300, top: 300 }, corner, box), { left: 200, top: 40, width: 200, height: 100, placed: true })
  // Without one (a new note), the default box beside the cell's top-right corner.
  assert.deepEqual(noteBoxRect(view, pins, corner, undefined), { left: 174 + NOTE_BOX.dx, top: 61 + NOTE_BOX.dy, width: NOTE_BOX.width, height: NOTE_BOX.height, placed: false })
  assert.equal(noteBoxRect(view, pins, corner, { x: 1, y: 1, width: 0, height: 5 }).placed, false, 'an empty rectangle is not a place')
})

test('a note\'s runs keep their weight, slant, lines, colour, size and face; only #rrggbb colours are used', () => {
  assert.deepEqual(noteRunStyle({ text: 'Cy:', bold: true, color: '#1f3864', size: 9, font: 'Arial' }, 1), { fontWeight: 'bold', color: '#1f3864', fontSize: '12px', fontFamily: '"Arial"' })
  assert.deepEqual(noteRunStyle({ text: 'x', italic: true, underline: true, strike: true, size: 9 }, 2), { fontStyle: 'italic', textDecoration: 'underline line-through', fontSize: '24px' })
  assert.deepEqual(noteRunStyle({ text: 'x', color: 'red;background:url(x)', font: 'A"B' }, 1), { fontFamily: '"AB"' })
  assert.equal(noteColor('#DBE8F5'), '#DBE8F5')
  assert.equal(noteColor('infoBackground'), undefined)
  assert.equal(noteColor(undefined), undefined)
})

test('a thread about a range is marked on its own cell, with its range to outline', () => {
  const places = [{ found: true, active: true, area: { x: 60, y: 30, width: 90, height: 45 }, cell: { x: 120, y: 60, width: 30, height: 15 } }]
  assert.deepEqual(commentMarkers([thread('t1')], places), [{ thread: 't1', x: 200, y: 80, count: 1, range: { x: 80, y: 40, width: 120, height: 60 } }])
})

test('a resolved thread is marked while it is selected, and only then', () => {
  const places = [{ found: true, active: true, area: { x: 82.5, y: 45.75, width: 48, height: 15 } }]
  const resolved = [thread('t1', { resolved: true })]
  assert.deepEqual(commentMarkers(resolved, places), [])
  assert.deepEqual(commentMarkers(resolved, places, 't2'), [])
  assert.deepEqual(commentMarkers(resolved, places, 't1'), [{ thread: 't1', x: 174, y: 61, count: 1 }])
})
