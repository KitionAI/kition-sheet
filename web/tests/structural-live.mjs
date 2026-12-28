import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'
import init, { SheetDocument } from '../public/engine/kition_sheet_kit.js'

await init({ module_or_path: await readFile(new URL('../public/engine/kition_sheet_kit_bg.wasm', import.meta.url)) })
const name = 'Structure.xlsx'
const empty = new Uint8Array()
const run = (doc, command, params) => JSON.parse(doc.execute(command, JSON.stringify(params)))
const scope = (doc, kind, command, params = {}) => JSON.parse(doc.collaborationScope(JSON.stringify({ kind, command, ...params })))
function room(t) {
  const a = SheetDocument.create(name, 800, 600)
  t.after(() => a.free())
  run(a, 'cell.set', { cell: 'H16', input: 'boundary' })
  const b = SheetDocument.openWithKdmState(name, empty, a.snapshot(), a.blobs())
  t.after(() => b.free())
  for (const doc of [a, b]) doc.startLive(0n)
  const sheet = scope(a, 'edit', '', {}).sheet
  const move = (axis, at, count, kind) => ({ scope: sheet, axis, at, count, kind })
  return { a, b, sheet, move }
}
function batch(doc) {
  // Older engines have a bytes-only export; it makes the missing move visible.
  return doc.exportLiveBatch?.() ?? { changes: doc.exportLive() }
}
function receive(doc, seq, submission) {
  const saved = doc.editorState()
  doc.receiveLive(seq, submission.changes)
  doc.restoreEditorState(saved)
  if (submission.axisMoves?.length) doc.remoteAxisMoves(JSON.stringify(submission.axisMoves))
}

test('structural commands lease their destination on the durable sheet', t => {
  const { a, sheet } = room(t)
  const rows = [0, 1048576], cols = [0, 16384]
  const cases = [
    ['row.insert', { rows: '3:4' }, [2, 4], cols],
    ['row.delete', { rows: '8', count: 3 }, [7, 10], cols],
    ['column.insert', { cols: 'B:C', right: true }, rows, [3, 5]],
    ['column.delete', { cols: 'C' }, rows, [2, 3]],
    ['data.sort', { range: 'C4:E7' }, [3, 7], [2, 5]],
    ['cell.merge', { range: 'C4:E7' }, [3, 7], [2, 5]],
    ['edit.fillDown', { range: 'C4:E7' }, [4, 7], [2, 5]],
    ['edit.paste', { at: 'E4', text: 'a\tb\nc\td' }, [3, 5], [4, 6]],
    ['row.setHeight', { rows: '3:4' }, [2, 4], cols],
    ['column.setWidth', { cols: 'B:C' }, rows, [1, 3]],
    ['data.group', { cols: 'B:C' }, rows, [1, 3]],
    ['row.hide', { rows: '3:4' }, [2, 4], cols],
    ['data.filter', { range: 'C4:E7' }, [3, 7], [2, 5]],
  ]
  for (const [command, params, rows, cols] of cases) {
    assert.deepEqual(scope(a, 'write', command, params), { type: 'range', sheet, rows, cols }, command)
  }
  run(a, 'table.insert', { range: 'C4:E7', name: 'Items', header: true })
  assert.deepEqual(scope(a, 'write', 'table.resize', { table: 'Items', range: 'C4:D9' }),
    { type: 'range', sheet, rows: [3, 9], cols: [2, 5] })
  for (const variant of ['freezePanes', 'freezeTopRow', 'freezeFirstColumn', 'freezeRows', 'freezeColumns', 'unfreezePanes']) {
    assert.deepEqual(scope(a, 'write', 'view.' + variant), { type: 'item', sheet, id: sheet + '/frozen-panes' })
  }
  run(a, 'edit.copy', { range: 'C4:D7' })
  assert.deepEqual(scope(a, 'range', 'edit.pasteSpecial', { at: 'F9', what: 'columnWidths' }),
    { type: 'range', sheet, rows, cols: [5, 7] })
  for (const command of ['sheet.rename', 'sheet.hide', 'sheet.move', 'sheet.delete']) {
    assert.deepEqual(scope(a, 'write', command), { type: 'sheet', sheet }, command)
  }
})

test('a merged area that comes along is leased with the areas it replaces', t => {
  const { a, sheet } = room(t)
  for (const range of ['C3:D3', 'D2:E2']) run(a, 'cell.merge', { range })
  const areas = (command, params) => scope(a, 'write', command, params).map(part => JSON.parse(part)).sort((x, y) => x.rows[0] - y.rows[0] || x.cols[0] - y.cols[0])
  const range = (row, from, to) => ({ type: 'range', sheet, rows: [row, row + 1], cols: [from, to] })
  assert.deepEqual(areas('edit.moveCells', { from: 'D2:E2', to: 'D3' }), [range(1, 3, 5), range(2, 2, 4), range(2, 3, 5)])
  run(a, 'edit.copy', { range: 'D2:E2' })
  assert.deepEqual(areas('edit.paste', { at: 'D3' }), [range(2, 2, 4), range(2, 3, 5)])
  // C3:D3 is across the edge of the cells that make room: it stays there, and the copy replaces it.
  assert.deepEqual(areas('edit.moveCells', { from: 'D2:E2', to: 'D3', copy: true, insert: 'down' }),
    [range(2, 2, 4), { ...range(2, 3, 5), rows: [2, 1048576] }])
})

test('an inserted copy leases the merged areas it lands on once there is room', t => {
  const { a, sheet } = room(t)
  for (const range of ['A2:B2', 'D3:D4']) run(a, 'cell.merge', { range })
  // The room at D4 opens D3:D4, and the area that comes along lands inside it.
  const params = { from: 'A1:B2', to: 'D4', copy: true, insert: 'down' }
  const range = (rows, cols) => ({ type: 'range', sheet, rows, cols })
  const parts = scope(a, 'write', 'edit.moveCells', params).map(part => JSON.parse(part)).sort((x, y) => x.rows[0] - y.rows[0])
  assert.deepEqual(parts, [range([2, 4], [3, 4]), range([3, 1048576], [3, 5])])
})

test('a copied row leases no merged area that its new row pushes down', t => {
  const { a, sheet } = room(t)
  for (const range of ['A1:B1', 'A2:A3']) run(a, 'cell.merge', { range })
  assert.deepEqual(scope(a, 'write', 'edit.moveCells', { from: '1:1', to: 'A2', copy: true, insert: 'down' }),
    { type: 'range', sheet, rows: [1, 2], cols: [0, 16384] })
})

test('whole rows are leased from the first column on, wherever in the row they are dropped', t => {
  const { a, sheet } = room(t)
  run(a, 'cell.merge', { range: 'A2:C2' })
  assert.deepEqual(scope(a, 'write', 'edit.moveCells', { from: '1:1', to: 'D2', copy: true }),
    { type: 'range', sheet, rows: [1, 2], cols: [0, 16384] })
})

test('a pasted column width leases no merged area it leaves alone', t => {
  const { a, sheet } = room(t)
  run(a, 'cell.merge', { range: 'C100:D100' })
  const html = '<table><col width="80"><tr><td>Total</td></tr></table>'
  assert.deepEqual(scope(a, 'write', 'edit.paste', { at: 'C1', text: 'Total', html }),
    { type: 'range', sheet, rows: [0, 1048576], cols: [2, 3] })
})

test('an export describes each operation and repeats only its unacknowledged suffix', t => {
  const { a, move } = room(t)
  run(a, 'row.insert', { rows: '3:4' })
  run(a, 'column.delete', { cols: 'B' })
  const prefix = batch(a)
  const first = [move('rows', 2, 2, 'insert'), move('columns', 1, 1, 'delete')]
  assert.deepEqual(prefix.axisMoves, first)
  run(a, 'row.delete', { rows: '5:6' })
  run(a, 'column.insert', { cols: 'C:D' })
  const suffix = [move('rows', 4, 2, 'delete'), move('columns', 2, 2, 'insert')]
  assert.deepEqual(batch(a).axisMoves, [...first, ...suffix])
  a.acceptLive(1n, prefix.changes)
  assert.deepEqual(batch(a).axisMoves, suffix)
  a.acceptLive(2n, batch(a).changes)
  run(a, 'data.sort', { range: 'A1:H16' })
  run(a, 'edit.moveCells', { from: 'H16', to: 'F12' })
  run(a, 'cell.set', { cell: 'K40', input: 'materialize lines' })
  assert.deepEqual(batch(a).axisMoves ?? [], [])
})

test('receive rewrites the pending position and eliminates a second deletion of the same row', t => {
  const { a, b, move } = room(t)
  run(a, 'row.insert', { rows: '7' })
  run(b, 'row.insert', { rows: '2:3' })
  let peer = batch(b)
  receive(a, 1n, peer)
  b.acceptLive(1n, peer.changes)
  const rebased = batch(a)
  assert.deepEqual(rebased.axisMoves, [move('rows', 8, 1, 'insert')])
  receive(b, 2n, rebased)
  a.acceptLive(2n, rebased.changes)
  for (const doc of [a, b]) run(doc, 'row.delete', { rows: '4' })
  peer = batch(b)
  receive(a, 3n, peer)
  assert.deepEqual(batch(a).axisMoves ?? [], [])
})

test('a sparse open edit and host lease follow the same batch and checkpoint', async t => {
  const { a, b, sheet, move } = room(t)
  run(a, 'select.set', { range: 'D8' })
  run(a, 'editor.formula', { text: 'draft value', start: 2, end: 5 })
  run(a, 'editor.preedit', { text: 'ni', cursor: 1 })
  const before = JSON.parse(a.inspect())
  const held = scope(a, 'edit', '')
  assert.deepEqual(held, { type: 'range', sheet, rows: [7, 8], cols: [3, 4] })
  run(b, 'row.insert', { rows: '3:4' })
  run(b, 'column.delete', { cols: 'B' })
  const submission = batch(b)
  assert.deepEqual(submission.axisMoves, [move('rows', 2, 2, 'insert'), move('columns', 1, 1, 'delete')])
  const { moveRectangle } = await import('@kition/base/protocol')
  const lease = submission.axisMoves.reduce(moveRectangle, { scope: sheet, rows: held.rows, cols: held.cols })
  receive(a, 1n, submission)
  b.acceptLive(1n, submission.changes)
  const after = JSON.parse(a.inspect())
  assert.deepEqual([after.active, after.editText, after.preedit], ['C10', 'draft value', before.preedit])
  const dest = { type: 'range', sheet, rows: [9, 10], cols: [2, 3] }
  assert.deepEqual(scope(a, 'edit', ''), dest)
  assert.deepEqual({ ...dest, rows: lease.rows, cols: lease.cols }, dest)
  assert.deepEqual(scope(b, 'range', 'cell.set', { cell: 'C10' }), dest)
  assert.deepEqual(a.snapshot(), b.snapshot())
  const reopened = SheetDocument.openWithKdmState(name, b.save(name), b.snapshot(), b.blobs())
  t.after(() => reopened.free())
  assert.deepEqual(reopened.snapshot(), b.snapshot())
  assert.deepEqual(reopened.version(), b.version())
})

test('edits in the implicit empty tail still travel with their logical rows', t => {
  const { a, b, move } = room(t)
  run(a, 'select.set', { range: 'D900000' })
  run(a, 'editor.formula', { text: 'tail draft', start: 1, end: 1 })
  run(b, 'row.insert', { rows: '800000:800001' })
  const submission = batch(b)
  assert.deepEqual(submission.axisMoves, [move('rows', 799999, 2, 'insert')])
  receive(a, 1n, submission)
  assert.equal(JSON.parse(a.inspect()).active, 'D900002')
  b.acceptLive(1n, submission.changes)
  run(b, 'row.delete', { rows: '900002' })
  receive(a, 2n, batch(b))
  const removed = JSON.parse(a.inspect())
  assert.equal(removed.editing, false)
  assert.match(removed.notice.text, /removed|deleted/i)
  assert.equal(run(a, 'cell.get', { cell: 'D900001' }).value, null)
})

test('a receiver keeps a draft on a locally inserted row across a peer deletion', t => {
  const { a, b, move } = room(t)
  run(a, 'row.insert', { rows: '3:4' })
  run(a, 'select.set', { range: 'D3' })
  run(a, 'editor.formula', { text: 'mine on a new row', start: 2, end: 4 })
  run(b, 'row.delete', { rows: '3' })
  const peer = batch(b)
  assert.deepEqual(peer.axisMoves, [move('rows', 2, 1, 'delete')])
  receive(a, 1n, peer)
  assert.deepEqual([JSON.parse(a.inspect()).active, JSON.parse(a.inspect()).editText], ['D3', 'mine on a new row'])
  assert.deepEqual(batch(a).axisMoves, [move('rows', 2, 2, 'insert')])
})

test('undo and redo export inverse structural moves on the same sheet', t => {
  const { a, b, move } = room(t)
  run(a, 'row.insert', { rows: '2:3' })
  const submit = (seq, kind) => {
    const exported = batch(a)
    assert.deepEqual(exported.axisMoves, [move('rows', 1, 2, kind)])
    receive(b, seq, exported)
    a.acceptLive(seq, exported.changes)
    assert.deepEqual(a.snapshot(), b.snapshot())
  }
  submit(1n, 'insert')
  a.undo()
  submit(2n, 'delete')
  a.redo()
  submit(3n, 'insert')
})

test('a cut between sheets guards its source and its destination', t => {
  const { a, sheet } = room(t)
  run(a, 'sheet.insert', { name: 'Second' })
  const second = scope(a, 'edit', '').sheet
  run(a, 'sheet.activate', { sheet: 0 })
  run(a, 'edit.cut', { range: 'G15:H16' })
  run(a, 'sheet.activate', { sheet: 'Second' })
  const areas = scope(a, 'range', 'edit.paste', { at: 'E7' }).map(raw => JSON.parse(raw))
  assert.deepEqual(areas.find(r => r.sheet === sheet), { type: 'range', sheet, rows: [14, 16], cols: [6, 8] })
  assert.deepEqual(areas.find(r => r.sheet === second), { type: 'range', sheet: second, rows: [6, 8], cols: [4, 6] })
  assert.equal(areas.length, 2)
  // An agent's paste is scoped by what its own call copied, not by what the person cut.
  const person = a.editorState()
  a.executeAs('edit.copy', JSON.stringify({ range: 'A1:B1' }), JSON.stringify(['agent', 'agent:test', 'ai/run']))
  a.restoreEditorState(person)
  assert.deepEqual(scope(a, 'range', 'edit.paste', { at: 'E7', asAgent: true }), { type: 'range', sheet: second, rows: [6, 7], cols: [4, 6] })
})

test('a new drawing object takes no lease, and an unknown sheet is an error, not an unleased edit', t => {
  const { a, sheet } = room(t)
  // Q11: a new object has a new id nobody else can be editing.
  for (const command of ['drawing.insert', 'shape.insert', 'chart.insert', 'image.insert', 'insert.equation']) {
    assert.equal(a.collaborationScope(JSON.stringify({ kind: 'object', command })), undefined, command)
  }
  // Moving the cell cursor needs no lease; a cell edit leases its cell.
  assert.equal(a.collaborationScope(JSON.stringify({ kind: 'key', key: 'ArrowDown' })), undefined)
  assert.deepEqual(scope(a, 'range', 'cell.set', { cell: 'B3' }), { type: 'range', sheet, rows: [2, 3], cols: [1, 2] })
  // L4: a request whose scope cannot be computed throws; the editor refuses it.
  assert.throws(() => a.collaborationScope(JSON.stringify({ command: 'cell.set', cell: 'B3' })), /cannot compute the lease scope/)
})
