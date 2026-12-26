// A workbook's pictures and kept parts are in the host's store before a file that only names them is
// written, and in the engine before a file that carries its own pictures is. The workbook's own file
// is written whatever it lacks.
import test from 'node:test'
import assert from 'node:assert/strict'
import { WorkbookAssets } from './assetStore.ts'
import { writeCopy } from './exportFile.ts'

const bytes = (text) => new TextEncoder().encode(text)
const tick = () => new Promise((done) => setTimeout(done, 1))

/** An engine that has `have` and lacks `lacks` (name → text; the hash is the name), and says what it was asked. */
function engine({ have = {}, lacks = [] }) {
  const held = new Map(Object.entries(have).map(([hash, text]) => [hash, bytes(text)]))
  const calls = []
  return {
    calls,
    held,
    save: async () => (calls.push('save'), bytes([...held.keys()].join())),
    invoke: async (method, ...args) => {
      calls.push([method, args[0]].filter((part) => part !== undefined).join(' '))
      if (method === 'assets') return JSON.stringify([...held.keys(), ...lacks.filter((hash) => !held.has(hash))].map((hash) => ({ hash, mime: 'image/png', have: held.has(hash) })))
      if (method === 'assetBytes') return held.get(args[0]) ?? new Uint8Array()
      if (method === 'addAsset') return held.set(args[0], args[1]), true
      if (method === 'bytesAs') {
        const missing = lacks.filter((hash) => !held.has(hash)).length
        if (missing && !args[0].endsWith('.ksheet')) throw new Error(`${missing} pictures of this workbook have not arrived`)
        return bytes([...held.keys()].join())
      }
      throw new Error(method)
    },
  }
}

/** A host's store: slow, and refusing when `takes` says so. */
function store(kept = {}, takes = () => true) {
  const files = new Map(Object.entries(kept).map(([hash, text]) => [hash, bytes(text)]))
  const puts = []
  return {
    files,
    puts,
    put: async (data, mime) => {
      const hash = [...'abcdef'].find((name) => new TextDecoder().decode(data) === `bytes of ${name}`) ?? 'other'
      puts.push(hash)
      await tick()
      if (!takes(hash)) throw new Error('the store is full')
      files.set(hash, data)
      return hash
    },
    get: async (hash) => (await tick(), files.has(hash) ? files.get(hash).buffer : null),
  }
}

const NAMES = { a: 'bytes of a', b: 'bytes of b' }

/** The assets of `doc`, a file waiting half a second for `host`; `heard`: what the editor was told. */
function assetsOf(doc, host, heard = []) {
  return new WorkbookAssets(doc, host, { shown: () => heard.push('shown'), lacking: (what, count) => heard.push(`${count} ${what}`) }, 500)
}

/** Saves the workbook's own file at `path` as the session does: the bytes taken first; answers what was written. */
async function save(assets, doc, path) {
  const taken = await doc.save()
  return assets.writeOwn(path, taken, async (data) => new TextDecoder().decode(data))
}

/** A host that writes copies, in the order things happen. */
function writer(log, path = 'Plan.xlsx') {
  return { init: { document: { path, name: path } }, exportFile: async (target, data) => (log.push(`write ${target} ${new TextDecoder().decode(data)}`), target) }
}

test('Save as Kition Sheet stores every picture before the file is written', async () => {
  const doc = engine({ have: NAMES })
  const host = store()
  const assets = assetsOf(doc, host)
  const log = []
  assert.equal(await writeCopy((name) => doc.invoke('bytesAs', name), writer(log), 'ksheet', assets), 'Plan.ksheet')
  assert.deepEqual([...host.files.keys()].sort(), ['a', 'b'])
  assert.deepEqual(log, ['write Plan.ksheet a,b'])
  // Stored once.
  assert.deepEqual(await assets.store(), [])
  assert.deepEqual(host.puts.sort(), ['a', 'b'])
})

test('a store that refuses a picture leaves no file, and the next try sends it again', async () => {
  let full = true
  const doc = engine({ have: NAMES })
  const host = store({}, (hash) => hash !== 'b' || !full)
  const assets = assetsOf(doc, host)
  const log = []
  const copy = () => writeCopy((name) => doc.invoke('bytesAs', name), writer(log), 'ksheet', assets)
  await assert.rejects(copy(), /^Error: 1 of this workbook's pictures and kept parts could not be stored/)
  assert.deepEqual(log, [])
  full = false
  assert.equal(await copy(), 'Plan.ksheet')
  assert.deepEqual(host.puts, ['a', 'b', 'b'])
  // A host without a store takes nothing.
  await assert.rejects(writeCopy((name) => doc.invoke('bytesAs', name), writer(log), 'ksheet', assetsOf(doc, { put: async () => null, get: async () => null })), /^Error: 2 of/)
})

test('an Excel copy waits for the pictures on their way, and one that never comes leaves no file', async () => {
  const doc = engine({ have: { a: NAMES.a }, lacks: ['b'] })
  const log = []
  const assets = assetsOf(doc, store({ b: NAMES.b }))
  const early = assets.fetch()
  assert.equal(await writeCopy((name) => doc.invoke('bytesAs', name), writer(log, 'Plan.ksheet'), 'xlsx', assets), 'Plan.xlsx')
  assert.deepEqual(log, ['write Plan.xlsx a,b'])
  assert.deepEqual(await early, [])
  assert.equal(doc.calls.filter((call) => call === 'addAsset b').length, 1, 'asked for once')

  const gone = engine({ have: { a: NAMES.a }, lacks: ['b'] })
  await assert.rejects(writeCopy((name) => gone.invoke('bytesAs', name), writer(log, 'Plan.ksheet'), 'xlsx', assetsOf(gone, store())), /1 pictures of this workbook have not arrived/)
  assert.equal(log.length, 1)
})

test("the workbook's own file is written whatever the store refuses, and that is said once", async () => {
  let full = true
  const doc = engine({ have: NAMES })
  const host = store({}, (hash) => hash !== 'b' || !full)
  const heard = []
  const assets = assetsOf(doc, host, heard)
  assert.equal(await save(assets, doc, 'Plan.ksheet'), 'a,b')
  assert.equal(await save(assets, doc, 'Plan.ksheet'), 'a,b')
  assert.deepEqual(heard, ['1 unstored'])
  assert.deepEqual(host.puts, ['a', 'b', 'b'], 'the next save sends it again')
  full = false
  await save(assets, doc, 'Plan.ksheet')
  assert.deepEqual([...host.files.keys()].sort(), ['a', 'b'])
  assert.deepEqual(heard, ['1 unstored'])
})

test("the workbook's own Excel file holds the pictures that were on their way, and is written without the others", async () => {
  const doc = engine({ have: { a: NAMES.a }, lacks: ['b'] })
  const heard = []
  assert.equal(await save(assetsOf(doc, store({ b: NAMES.b }), heard), doc, 'Plan.xlsx'), 'a,b')
  assert.deepEqual(heard, ['shown'])

  const gone = engine({ have: { a: NAMES.a }, lacks: ['b'] })
  const assets = assetsOf(gone, store(), heard)
  assert.equal(await save(assets, gone, 'Plan.xlsx'), 'a')
  assert.equal(await save(assets, gone, 'Plan.xlsx'), 'a')
  assert.deepEqual(heard, ['shown', '1 missing'])
  // A file without pictures lacks none.
  assert.equal(await save(assetsOf(gone, store(), heard), gone, 'Plan.csv'), 'a')
  assert.deepEqual(heard, ['shown', '1 missing'])
})

test('a store that does not answer holds a file back once, and not for good', { timeout: 10_000 }, async () => {
  const doc = engine({ have: { a: NAMES.a }, lacks: ['b'] })
  let answer
  const heard = []
  const assets = assetsOf(doc, { put: () => new Promise(() => {}), get: () => new Promise((done) => (answer = done)) }, heard)
  // The editor follows the changes: its way there and back has no end.
  void assets.follow(true)
  void assets.follow(false)
  assert.equal(await save(assets, doc, 'Plan.xlsx'), 'a')
  assert.deepEqual(heard, ['1 missing'])
  const at = performance.now()
  assert.equal(await save(assets, doc, 'Plan.xlsx'), 'a')
  assert.ok(performance.now() - at < 400, 'the second save does not wait')
  await assert.rejects(writeCopy((name) => doc.invoke('bytesAs', name), writer([], 'Plan.ksheet'), 'xlsx', assets), /1 pictures of this workbook/)
  // It comes after all.
  answer(bytes(NAMES.b).buffer)
  await tick()
  assert.equal(await save(assets, doc, 'Plan.xlsx'), 'a,b')
  assert.deepEqual(heard, ['1 missing', 'shown'])
})
