import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import init, { SheetDocument } from '../public/engine/kition_sheet_kit.js'

await init({ module_or_path: await readFile(new URL('../public/engine/kition_sheet_kit_bg.wasm', import.meta.url)) })
const first = SheetDocument.create('Shared.xlsx', 800, 600)
const run = (doc, command, params) => JSON.parse(doc.execute(command, JSON.stringify(params)))
const set = (doc, cell, input) => run(doc, 'cell.set', { cell, input })
const value = (doc, cell) => run(doc, 'cell.get', { cell }).value
// Give both replicas the same cells and line identities before either starts typing.
set(first, 'B2', 'before B2')
set(first, 'C3', 'before C3')
const second = SheetDocument.openWithReplica('Shared.xlsx', new Uint8Array(), first.snapshot(), first.blobs())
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
} finally {
  first.free()
  second.free()
}
