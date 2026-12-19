// Pictures travel as host assets (kit-data sheet.md Q6): the KDM state and the live batches hold
// `kition-asset:` references, never the bytes; a peer lists what it lacks and takes the bytes the
// host keeps, checked against their hash.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import test from 'node:test'
import init, { SheetDocument } from '../public/engine/kition_sheet_kit.js'

await init({ module_or_path: await readFile(new URL('../public/engine/kition_sheet_kit_bg.wasm', import.meta.url)) })
const name = 'Pictures.xlsx'
const run = (doc, command, params) => JSON.parse(doc.execute(command, JSON.stringify(params)))
// A 1×1 PNG.
const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64')
const hash = createHash('sha256').update(png).digest('hex')
const contains = (haystack, needle) => Buffer.from(haystack).indexOf(needle) >= 0

test('a picture is a reference: no bytes in snapshots, blobs or live batches; a peer fetches them', t => {
  const a = SheetDocument.create(name, 800, 600)
  t.after(() => a.free())
  run(a, 'cell.set', { cell: 'A1', input: 'logo' })
  const b = SheetDocument.openWithKdmState(name, new Uint8Array(), a.snapshot(), a.blobs())
  t.after(() => b.free())
  for (const doc of [a, b]) doc.startLive(0n)
  run(a, 'image.insert', { base64: png.toString('base64'), mime: 'image/png', at: 'B2' })
  const batch = a.exportLiveBatch?.() ?? { changes: a.exportLive() }
  assert.ok(contains(batch.changes, `kition-asset:${hash}`), 'the change names the asset')
  assert.ok(!contains(batch.changes, png), 'the change carries no picture bytes')
  assert.equal(a.blobs().length, 0)
  assert.equal(a.blobsSince(new Uint8Array()).length, 0)
  assert.ok(!contains(a.snapshot(), png))
  assert.deepEqual(JSON.parse(a.assets()).find(x => x.hash === hash), { hash, mime: 'image/png', have: true })
  assert.deepEqual([...a.assetBytes(hash)], [...png])

  b.receiveLive(1n, batch.changes)
  a.acceptLive(1n, batch.changes)
  assert.deepEqual(JSON.parse(b.assets()).find(x => x.hash === hash), { hash, mime: 'application/octet-stream', have: false })
  assert.equal(b.assetBytes(hash).length, 0)
  assert.throws(() => b.addAsset(hash, new Uint8Array([1, 2, 3])), /another hash/)
  assert.equal(b.addAsset(hash, png), true)
  assert.equal(JSON.parse(b.assets()).find(x => x.hash === hash).have, true)
  // Saved, the peer's file has the picture's bytes in the package: opened, it has them.
  const saved = SheetDocument.open(name, b.save(name))
  t.after(() => saved.free())
  assert.equal(JSON.parse(saved.assets()).find(x => x.hash === hash)?.have, true)
})
