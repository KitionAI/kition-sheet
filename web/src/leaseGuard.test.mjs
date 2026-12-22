// Leases while a workbook is co-edited (kit-data sheet.md L1, L2, L4, Q11): an edit is refused
// and the person told when another session holds its scope, when the host cannot be reached, when
// the engine cannot compute the scope, and when a lease held since the edit began was lost before
// it commits. Scopes on different sheets never collide.
import test from 'node:test'
import assert from 'node:assert/strict'
import { agentLeaseScope, EditLease, gridLeases, overlaps, UNKNOWN_SCOPE } from './leaseGuard.ts'

const t = (key, params) => (params?.name ? `${key}:${params.name}` : key)
const cell = (sheet, row, col) => JSON.stringify({ type: 'range', sheet, rows: [row, row + 1], cols: [col, col + 1] })
const whole = (sheet) => JSON.stringify({ type: 'sheet', sheet })
const ann = { principalId: 'ann', name: 'Ann', self: false }
const me = { principalId: 'me', name: 'Me', self: true }

/** The SDK's lease store as the host would answer it: `answer` says what the host does with a request. */
function store(answer = 'grant') {
  let list = []
  const asked = []
  const leases = {
    available: true,
    list: () => list,
    subscribe: () => () => undefined,
    heldByOther: () => null,
    acquire: async (scope) => {
      asked.push(scope)
      if (answer === 'unreachable') return { granted: false, reason: 'unavailable', holder: null }
      const lease = { scope, holder: me }
      list = [...list, lease]
      return { granted: true, lease }
    },
    reconfirm: async (scope) => {
      const mine = list.find((l) => l.holder.self && l.scope === scope)
      if (mine) return { granted: true, lease: mine }
      const other = list.find((l) => !l.holder.self && l.scope === scope)
      if (other) return { granted: false, reason: 'held', holder: other.holder }
      return leases.acquire(scope)
    },
    release: async (scope) => { list = list.filter((l) => l.scope !== scope) },
  }
  gridLeases(leases)
  return { leases, asked, set: (next) => { list = next }, answer: (next) => { answer = next } }
}

/** An engine whose `collaborationScope` answers `scope` (a function of the request) and whose inspect says the cell is being edited. */
function engine(scope) {
  return {
    info: { inspected: { editing: true } },
    invoke: async (method, json) => {
      assert.equal(method, 'collaborationScope')
      const answer = scope(JSON.parse(json))
      if (answer instanceof Error) throw answer
      return answer
    },
  }
}

function host() {
  const notices = []
  return { notices, init: { capabilities: ['lease'] }, notify: (notice) => notices.push(notice) }
}

test('scopes on different sheets never collide, a whole sheet included', () => {
  assert.equal(overlaps(whole('a'), whole('b')), false)
  assert.equal(overlaps(whole('a'), whole('a')), true)
  assert.equal(overlaps(whole('a'), cell('a', 3, 3)), true)
  assert.equal(overlaps(whole('a'), cell('b', 3, 3)), false)
  assert.equal(overlaps(cell('a', 1, 1), cell('a', 1, 1)), true)
  assert.equal(overlaps(cell('a', 1, 1), cell('a', 1, 2)), false)
})

test("an agent's step asks for the scope of its own call's paste, not of the person's clipboard", async () => {
  const asked = []
  const doc = engine((request) => (asked.push(request), whole('a')))
  assert.equal(await agentLeaseScope('edit.paste', { at: 'E7', asAgent: false }, doc), whole('a'))
  assert.deepEqual(asked, [{ at: 'E7', command: 'edit.paste', kind: 'range', asAgent: true }])
})

test('a refusal because the host cannot be reached tells the person (L1)', async () => {
  const h = host()
  const { leases } = store('unreachable')
  const guard = new EditLease(h, leases, engine(() => cell('a', 0, 0)), t)
  let ran = false
  const result = await guard.dispatch({ kind: 'range' }, async () => { ran = true; return 1 }, false)
  assert.equal(result, null)
  assert.equal(ran, false)
  assert.deepEqual(h.notices, [{ level: 'warning', title: 'leaseUnavailable' }])
})

test('a refusal for another person names them', async () => {
  const h = host()
  const { leases, set } = store()
  set([{ scope: cell('a', 0, 0), holder: ann }])
  const guard = new EditLease(h, leases, engine(() => whole('a')), t)
  assert.equal(await guard.dispatch({ kind: 'sheet' }, async () => 1, false), null)
  assert.deepEqual(h.notices, [{ level: 'info', title: 'leaseHeld:Ann' }])
})

test('a scope the engine cannot compute is refused, not run unleased (L4)', async () => {
  const h = host()
  const { leases, asked } = store()
  const guard = new EditLease(h, leases, engine(() => new Error('cannot compute the lease scope: no KDM state')), t)
  let ran = false
  assert.equal(await guard.dispatch({ kind: 'range' }, async () => { ran = true }, false), null)
  assert.equal(ran, false)
  assert.deepEqual(asked, [])
  assert.deepEqual(h.notices, [{ level: 'warning', title: 'leaseUnknown' }])
  // An agent's step with that scope is refused by the store itself.
  assert.deepEqual(await leases.acquire(UNKNOWN_SCOPE), { granted: false, reason: 'unavailable', holder: null })
})

test('a request that needs no lease runs without one', async () => {
  const h = host()
  const { leases, asked } = store()
  const guard = new EditLease(h, leases, engine(() => null), t)
  assert.equal(await guard.dispatch({ kind: 'key', key: 'ArrowDown' }, async () => 7, false), 7)
  assert.deepEqual(asked, [])
  assert.deepEqual(h.notices, [])
})

test('a cell edit commits while its lease is still this session\'s, and keeps the edit open when it was lost (L2)', async () => {
  const h = host()
  const { leases, set } = store()
  const scope = cell('a', 4, 2)
  const guard = new EditLease(h, leases, engine(() => scope), t)
  const typed = []
  // Typing takes the cell's lease once; later keys reuse it.
  assert.equal(await guard.dispatch({ kind: 'edit' }, async () => { typed.push('x'); return true }, false), true)
  assert.equal(await guard.dispatch({ kind: 'edit' }, async () => { typed.push('y'); return true }, false), true)
  // The connection dropped, the lease expired and Ann took the cell: Enter does not commit.
  set([{ scope, holder: ann }])
  let committed = false
  assert.equal(await guard.dispatch({ kind: 'key', key: 'Enter' }, async () => { committed = true }, false), null)
  assert.equal(committed, false)
  assert.deepEqual(typed, ['x', 'y'])
  assert.deepEqual(h.notices, [{ level: 'info', title: 'leaseHeld:Ann' }])
})

test('a lease lost while nobody could be asked again refuses the commit and says so (L2)', async () => {
  const h = host()
  const { leases, set, answer } = store()
  const scope = cell('a', 1, 1)
  const guard = new EditLease(h, leases, engine(() => scope), t)
  assert.equal(await guard.dispatch({ kind: 'edit' }, async () => true, false), true)
  set([])
  answer('unreachable')
  assert.equal(await guard.dispatch({ kind: 'key', key: 'Enter' }, async () => true, false), null)
  assert.deepEqual(h.notices, [{ level: 'warning', title: 'leaseUnavailable' }])
})

test('a drag released with no lease of its own reconfirms the lease its press took, and cancels when it was lost (L2)', async () => {
  const h = host()
  const { leases, set } = store()
  const item = JSON.stringify({ type: 'item', sheet: 'a', id: 'shape-1' })
  const guard = new EditLease(h, leases, engine((target) => (target.kind === 'release' ? null : item)), t)
  assert.equal(await guard.dispatch({ kind: 'pointer' }, async () => 'down', true), 'down')
  set([{ scope: item, holder: ann }])
  let cancelled = false
  let released = false
  const result = await guard.dispatch({ kind: 'release' }, async () => { released = true }, false, async () => { cancelled = true })
  assert.equal(result, null)
  assert.equal(released, false)
  assert.equal(cancelled, true)
})
