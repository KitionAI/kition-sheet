import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import init, { SheetDocument } from '../public/engine/kition_sheet_kit.js'

await init({ module_or_path: await readFile(new URL('../public/engine/kition_sheet_kit_bg.wasm', import.meta.url)) })
const first = SheetDocument.create('Shared.xlsx', 800, 600)
const run = (doc, command, params) => JSON.parse(doc.execute(command, JSON.stringify(params)))
const set = (doc, cell, input) => run(doc, 'cell.set', { cell, input })
const value = (doc, cell) => run(doc, 'cell.get', { cell }).value
// Give both KDM states the same cells and line identities before either starts typing.
set(first, 'B2', 'before B2')
set(first, 'C3', 'before C3')
const second = SheetDocument.openWithKdmState('Shared.xlsx', new Uint8Array(), first.snapshot(), first.blobs())
try {
  assert.equal(typeof first.startLive, 'function', 'Sheet exposes ordered editing through its document export')
  first.startLive(0n)
  second.startLive(0n)
  set(first, 'B2', 'first writer')
  set(second, 'C3', 'second writer')

  function submit(writer, reader, seq) {
    const bytes = writer.exportLive()
    assert(bytes.length > 0, 'a local step exports a submission')
    reader.addBlobs(writer.blobs())
    reader.receiveLive(seq, bytes)
    writer.acceptLive(seq, bytes)
  }
  submit(first, second, 1n)
  submit(second, first, 2n)
  for (const doc of [first, second]) {
    assert.equal(value(doc, 'B2'), 'first writer')
    assert.equal(value(doc, 'C3'), 'second writer')
  }
  assert.deepEqual(first.snapshot(), second.snapshot())
  first.undo()
  submit(first, second, 3n)
  for (const doc of [first, second]) {
    assert.equal(value(doc, 'B2'), 'before B2')
    assert.equal(value(doc, 'C3'), 'second writer')
  }
  assert.deepEqual(first.snapshot(), second.snapshot())
  run(first, 'select.set', { range: 'B2' })
  run(first, 'editor.formula', { text: 'local draft', start: 2, end: 5 })
  run(first, 'editor.preedit', { text: 'ni', cursor: 1 })
  const presence = () => JSON.parse(first.collaborationPresence())
  const caret = presence().caret
  const selected = presence().textRange
  const before = JSON.parse(first.inspect())
  assert(before.editing && before.preedit.text === 'ni')
  const geometry = targets => JSON.parse(first.collaborationPlaces(JSON.stringify(targets)))
  const cellId = caret.object
  const [box, cursor, tint] = geometry([cellId, caret, selected])
  assert(box?.length && box[0][2] > 0 && box[0][3] > 0, 'object selection has positive cell bounds')
  assert(cursor?.length && tint?.length, 'caret and selected text have visible geometry')
  const destination = JSON.parse(first.collaborationScope(JSON.stringify({ kind: 'range', command: 'range.setValues', range: 'C2', values: [[1, 2], [3, 4]] })))
  assert.deepEqual(destination.rows, [1, 3])
  assert.deepEqual(destination.cols, [2, 4])
  const saved = first.editorState()
  run(second, 'row.insert', { rows: '1:1' })
  submit(second, first, 4n)
  first.restoreEditorState(saved)
  const shifted = JSON.parse(first.inspect())
  assert.equal(shifted.active, 'B3')
  assert.equal(shifted.editText, 'local draft')
  assert.deepEqual(shifted.preedit, before.preedit)
  assert.deepEqual(presence().caret, caret)
  assert(geometry([cellId])[0][0][1] > box[0][1], 'the same cell object moves down on screen')
  assert.deepEqual(presence().textRange, selected)
  run(second, 'row.delete', { rows: '3:3' })
  submit(second, first, 5n)
  const deleted = JSON.parse(first.inspect())
  assert.equal(deleted.editing, false)
  assert.match(deleted.notice.text, /removed|deleted/i)
} finally {
  first.free()
  second.free()
}
