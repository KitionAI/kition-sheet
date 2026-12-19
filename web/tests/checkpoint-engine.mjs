import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'
import init, { SheetDocument } from '../public/engine/kition_sheet_kit.js'

await init({ module_or_path: await readFile(new URL('../public/engine/kition_sheet_kit_bg.wasm', import.meta.url)) })
const name = 'Checkpoint.xlsx'
const empty = new Uint8Array()
const run = (doc, command, params) => JSON.parse(doc.execute(command, JSON.stringify(params)))
const set = (doc, cell, input) => run(doc, 'cell.set', { cell, input })
const value = (doc, cell) => run(doc, 'cell.get', { cell }).value
const save = doc => [doc.save(name), doc.snapshot(), doc.blobs()]
const changesSince = (doc, version) => JSON.parse(new TextDecoder().decode(doc.exportChanges(version))).changes
const sameBytes = (first, second, message) => assert(Buffer.from(first).equals(Buffer.from(second)), message)

// Check the stored tool fields themselves. A join must preserve an already correct
// checkpoint, including the object left behind when a cell is cleared or undone.
function checkpointPositions(snapshot, expected) {
  const { objects } = JSON.parse(new TextDecoder().decode(snapshot))
  const sheet = objects[objects.workbook.sheets[0]]
  const axis = field => {
    const lines = [...new Set(sheet[field])].filter(id => objects[id] && !objects[id].gone)
    lines.forEach((id, i) => assert.equal(objects[id].index, i, `${field} index for ${id}`))
    return lines
  }
  const rows = axis('rows')
  const cols = axis('columns')
  for (const [row, col, address] of expected) {
    const id = sheet.cells[`${rows[row]}:${cols[col]}`]
    assert.equal(objects[id]?.address, `${sheet.sheetId}!${address}`, address)
    assert.equal(objects[id]?.label, `sheet:${sheet.sheetId}!${address}`, address)
  }
}

function room(t, count) {
  const docs = []
  let seq = 0n
  const track = doc => {
    docs.push(doc)
    t.after(() => doc.free())
    doc.startLive(seq)
    return doc
  }
  const join = pair => track(SheetDocument.openWithKdmState(name, ...pair))
  const host = track(SheetDocument.create(name, 800, 600))
  while (docs.length < count) join([empty, host.snapshot(), host.blobs()])
  const submit = writer => {
    const batch = writer.exportLive()
    assert(batch.length > 0, 'a writer has a submission')
    seq += 1n
    for (const reader of docs) {
      if (reader === writer) continue
      reader.addBlobs(writer.blobs())
      reader.receiveLive(seq, batch)
    }
    writer.acceptLive(seq, batch)
  }
  return { docs, join, submit }
}

test('a late editor opens at the agreed version after concurrent edits and personal undo', t => {
  const { docs: [host, peer], join, submit } = room(t, 2)
  set(host, 'B2', 'alpha')
  set(peer, 'C3', 'bravo')
  submit(host)
  submit(peer)
  host.undo()
  submit(host)
  run(host, 'select.set', { range: 'C4' })
  if (host.exportLive().length) submit(host)
  const version = host.version()
  const late = join(save(host))
  t.diagnostic(JSON.stringify(changesSince(late, version)).slice(0, 1500))
  assert.deepEqual(late.version(), version, 'opening the checkpoint keeps its agreed version')
  assert.deepEqual(changesSince(late, version), [])
  assert.equal(late.exportLive().length, 0)
  checkpointPositions(host.snapshot(), [[1, 1, 'B2'], [2, 2, 'C3']])
  set(late, 'D4', 'third')
  submit(late)
  for (const doc of [host, peer]) {
    assert.equal(value(doc, 'D4'), 'third')
    sameBytes(doc.snapshot(), late.snapshot(), 'the existing editors accept the first late edit')
  }
})

test('three writers reopen the exact KDM state bytes after grid and drawing edits', t => {
  const { docs: [host, peer, third], join, submit } = room(t, 3)
  set(host, 'B2', '7')
  submit(host)
  set(peer, 'C3', '=B2*2')
  submit(peer)
  set(third, 'F20', 'temporary')
  submit(third)
  run(host, 'row.insert', { rows: '2:2' })
  submit(host)
  run(peer, 'column.insert', { cols: 'B:B' })
  submit(peer)
  run(third, 'edit.clearContents', { range: 'G21' })
  submit(third)
  run(host, 'shape.insert', { kind: 'rectangle', at: 'E5', width: 120, height: 40, text: 'Saved shape' })
  submit(host)
  // All three writers extend the same sparse axes from their last agreed point.
  set(host, 'L32', 'one')
  set(peer, 'M33', 'two')
  set(third, 'N34', 'three')
  for (const writer of [host, peer, third]) submit(writer)
  const version = host.version()
  const snapshot = host.snapshot()
  for (const doc of [peer, third]) sameBytes(doc.snapshot(), snapshot, 'all live KDM states agree before save')
  const pair = save(host)
  const reopened = join(pair)
  assert.equal(value(reopened, 'C3'), 7)
  assert.equal(value(reopened, 'D4'), 14)
  assert.equal(value(reopened, 'G21'), null)
  t.diagnostic(JSON.stringify(changesSince(reopened, version)).slice(0, 1500))
  sameBytes(reopened.snapshot(), snapshot, 'a cold reopen preserves every snapshot byte')
  sameBytes(reopened.exportChanges(empty), host.exportChanges(empty), 'full exports agree')
  sameBytes(reopened.blobs(), host.blobs(), 'checkpoint blobs agree')
  assert.deepEqual(reopened.version(), version)
  assert.deepEqual(changesSince(reopened, version), [])
  assert.equal(reopened.exportLive().length, 0)
  checkpointPositions(snapshot, [[2, 2, 'C3'], [3, 3, 'D4'], [20, 6, 'G21'], [31, 11, 'L32'], [32, 12, 'M33'], [33, 13, 'N34']])
  for (const [cell, text] of [['L32', 'one'], ['M33', 'two'], ['N34', 'three']]) assert.equal(value(reopened, cell), text)
  const reader = join(pair)
  set(reopened, 'A1', 'next')
  submit(reopened)
  assert.equal(value(reader, 'A1'), 'next')
  sameBytes(reader.snapshot(), reopened.snapshot(), 'both engines opened from the pair converge')
})

test('joining a saved pair from before every line carried an index keeps its revision', t => {
  const { docs: [host] } = room(t, 1)
  set(host, 'B2', 'saved')
  const [file, snapshot, blobs] = save(host)
  const content = JSON.parse(new TextDecoder().decode(snapshot))
  const sheet = content.objects[content.objects.workbook.sheets[0]]
  delete content.objects[sheet.rows[0]].index
  // Loading the snapshot alone gives the canonical bytes for this older checkpoint.
  const older = SheetDocument.openWithKdmState(name, empty, new TextEncoder().encode(JSON.stringify(content)), blobs)
  t.after(() => older.free())
  const agreed = older.snapshot()
  const reopened = SheetDocument.openWithKdmState(name, file, agreed, blobs)
  t.after(() => reopened.free())
  assert.equal(value(reopened, 'B2'), 'saved')
  sameBytes(reopened.version(), older.version(), 'opening keeps the older checkpoint version')
  sameBytes(reopened.snapshot(), agreed, 'opening preserves the older checkpoint bytes')
})

test('an outside cell edit opens as exactly one system import', t => {
  const { docs: [host] } = room(t, 1)
  set(host, 'A1', 'original')
  const [file, snapshot, blobs] = save(host)
  const version = host.version()
  const outside = SheetDocument.open(name, file)
  t.after(() => outside.free())
  set(outside, 'A1', 'changed outside')
  const reopened = SheetDocument.openWithKdmState(name, outside.save(name), snapshot, blobs)
  t.after(() => reopened.free())
  assert.equal(value(reopened, 'A1'), 'changed outside')
  const changes = changesSince(reopened, version)
  assert.equal(changes.length, 1)
  assert.deepEqual(changes[0].origin.slice(0, 3), ['system', 'kdm', 'import'])
})
