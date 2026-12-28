/**
 * Sheet's leases for live co-editing, apart from React: which scope a request needs, how grid
 * scopes collide, and the lease a cell edit or a gesture holds across its tool calls. The SDK's
 * lease store comes in from `leases.ts`, so this module runs in Node's tests too.
 */
import { colourOf, moveRectangle, type AxisMove } from '@kition/base/protocol'
import type { HostConnection, KitEngine, KitLeases, LeaseOutcome } from '@kition/base/editor'
import type { SheetInfo } from './sheet'

type Params = Record<string, unknown>
export type Target = { kind: 'sheet' | 'edit' | 'range' | 'object' | 'pointer' | 'release' | 'key' | 'write'; [key: string]: unknown }

export function commandTarget(command: string, params: Params): Target | null {
  if (params.peek === true) return null
  const target = { ...params, command }
  if (/^sheet\.(insert|rename|delete|move|copy|hide|unhide)$/.test(command)) return { ...target, kind: 'sheet' }
  if (/^(drawing|object|shape|image|chart|arrange|ink)\./.test(command) && !/\.(get|list|inspect|describe|state)$/.test(command)) return { ...target, kind: 'object' }
  if (/^(editor\.(formula|preedit|editText|insertText|validation|acceptFunction|cycleReference)|edit\.beginEdit|command\.runLine|formula\.insertFunction)$/.test(command)) return { ...target, kind: 'edit' }
  if (/^(cell|format|range|edit|paste|fill)\./.test(command) && !/\.(get|inspect|list|copy|find|selectAll|undo|redo|state|stats|goTo)$/.test(command)) return { ...target, kind: 'range' }
  // The engine's command catalogue distinguishes remaining workbook edits from queries.
  return { ...target, kind: 'write' }
}

/**
 * The scope of a request the engine could not compute (no KDM state yet, an unknown sheet or
 * object). It is never granted while the host coordinates leases: running the edit unleased could
 * overwrite another person's change unseen (L4). `null` means the request needs no lease.
 */
export const UNKNOWN_SCOPE = '!unknown'
async function scopeOf(doc: KitEngine, target: Target): Promise<string | null> {
  try {
    return await doc.invoke<string | null>('collaborationScope', JSON.stringify(target))
  } catch {
    return UNKNOWN_SCOPE
  }
}
export function agentLeaseScope(command: string, params: Params, doc: KitEngine) {
  const target = commandTarget(command, params)
  // The agent's call has a clipboard of its own: a paste is scoped by what that call copied.
  return target ? scopeOf(doc, { ...target, asAgent: true }) : null
}

export type Translate = (key: string, params?: Record<string, string | number>) => string
type Refusal = Extract<LeaseOutcome, { granted: false }>

/** Tells the person why an edit was not made: who holds it, or that nobody could be asked (L1).
 * A read-only refusal says nothing: the editor offers no edit then. */
export function notifyRefusal(host: HostConnection, t: Translate, refusal: Refusal | 'unknown') {
  if (refusal === 'unknown') return host.notify({ level: 'warning', title: t('leaseUnknown') })
  if (refusal.reason === 'unavailable') return host.notify({ level: 'warning', title: t('leaseUnavailable') })
  if (refusal.reason !== 'held') return
  const { holder } = refusal
  const coloured = holder && (holder.color || host.init.capabilities.includes('notice-color'))
  host.notify({
    level: 'info', title: holder ? t('leaseHeld', { name: holder.name }) : t('leaseHeldUnnamed'),
    ...(coloured && { color: colourOf(holder.principalId, holder.color) }),
  })
}

type GridScope = { type: 'range' | 'item' | 'sheet'; sheet: string; rows?: [number, number]; cols?: [number, number]; id?: string }

/** Whether two grid scopes collide. Scopes on different sheets never do, a whole sheet's included (Q11). */
export function overlaps(first: string, second: string) {
  if (first === second || first === '*' || second === '*') return true
  if (!first.startsWith('{') || !second.startsWith('{')) return false
  try {
    const a: GridScope = JSON.parse(first)
    const b: GridScope = JSON.parse(second)
    if (a.sheet !== b.sheet) return false
    if (a.type === 'sheet' || b.type === 'sheet') return true
    if (a.type === 'item' && b.type === 'item') return a.id === b.id
    const intersects = (x?: [number, number], y?: [number, number]) => x && y && x[0] < y[1] && y[0] < x[1]
    return a.type === 'range' && b.type === 'range' && intersects(a.rows, b.rows) && intersects(a.cols, b.cols)
  } catch {
    return false
  }
}

/** A gesture or a cell edit spans several tool calls. Resolve its callback on commit,
 * Escape, close or deletion, keeping the host grant across intermediate keystrokes. */
export class EditLease {
  private tail = Promise.resolve()
  private held: string | null = null
  private closed = false
  private gesture = false
  private host: HostConnection
  private leases: KitLeases
  private doc: KitEngine
  private t: Translate
  constructor(host: HostConnection, leases: KitLeases, doc: KitEngine, t: Translate) {
    this.host = host
    this.leases = leases
    this.doc = doc
    this.t = t
  }

  private async release() {
    const held = this.held
    this.held = null
    if (held) await this.leases.release(held)
  }

  move(moves: readonly AxisMove[]) {
    if (!this.held || !this.held.startsWith('{')) return
    const scope: GridScope = JSON.parse(this.held)
    if (scope.type !== 'range' || !scope.rows || !scope.cols) return
    let range = { scope: scope.sheet, rows: scope.rows, cols: scope.cols }
    for (const move of moves) {
      const next = moveRectangle(range, move)
      if (!next) { this.held = null; return }
      range = next
    }
    this.held = JSON.stringify({ ...scope, rows: range.rows, cols: range.cols })
  }

  close() {
    this.closed = true
    void this.release()
  }

  async afterRefresh() {
    const shown = this.doc.info.inspected as Partial<SheetInfo>
    if (!this.gesture && !shown.editing && !shown.shapeEditing) await this.release()
  }

  /** Whether the lease taken earlier (a cell editor's, a drag's press) is still this session's.
   * It may have expired while the connection was down and someone else may hold it now: an edit
   * committed then would overwrite theirs unseen. A lost lease keeps the edit open (L2). */
  private async reconfirm(scope: string) {
    const outcome = await this.leases.reconfirm(scope)
    if (outcome.granted) return true
    notifyRefusal(this.host, this.t, outcome as Refusal)
    return false
  }

  private async acquire(scope: string) {
    if (this.held === scope) return this.reconfirm(scope)
    if (scope === UNKNOWN_SCOPE) {
      notifyRefusal(this.host, this.t, 'unknown')
      return false
    }
    const leases = this.leases
    const outcome = await leases.acquire(scope)
    if (!outcome.granted) {
      notifyRefusal(this.host, this.t, outcome as Refusal)
      return false
    }
    if (this.closed) { if (outcome.lease) await leases.release(scope); return false }
    await this.release()
    this.held = outcome.lease ? scope : null
    return true
  }

  dispatch<T>(target: Target | null, action: () => Promise<T | null>, gesture: boolean, cancel?: () => Promise<unknown>) {
    const run = async () => {
      if (this.closed) return null
      if (target) {
        const scope = await scopeOf(this.doc, target)
        // A request that needs no lease of its own (a click elsewhere, a drawing's release) may
        // still commit what the held lease covers: that lease is confirmed first.
        const confirm = scope ?? this.held
        if (confirm && !await this.acquire(confirm)) {
          if (cancel) {
            this.gesture = false
            await cancel()
            await this.afterRefresh()
          }
          return null
        }
      }
      if (target?.kind !== 'write' || gesture) this.gesture = gesture
      try {
        return await action()
      } finally {
        if (!gesture) await this.afterRefresh()
      }
    }
    const result = this.tail.then(run)
    this.tail = result.then(() => undefined, () => undefined)
    return result
  }
}

/**
 * Makes the SDK's lease store follow the grid: a request's scope may be several ranges (each asked
 * for, all let go when one is refused), and scopes collide by `overlaps`, not only when equal. The
 * person's edits and an agent's steps share this store. Returns the undo.
 */
export function gridLeases(leases: KitLeases) {
  const { acquire, release, reconfirm } = leases
  const parts = (scope: string): string[] => scope.startsWith('[') ? JSON.parse(scope) : [scope]
  const unknown: LeaseOutcome = { granted: false, reason: 'unavailable', holder: null }
  leases.acquire = async (scope, options) => {
    if (!scope) return acquire(scope, options)
    if (scope === UNKNOWN_SCOPE) return unknown
    const grants = []
    for (const part of parts(scope)) {
      const conflict = leases.list().find(l => !l.holder.self && overlaps(part, l.scope))
      const outcome = conflict ? { granted: false, reason: 'held', holder: conflict.holder } as const : await acquire(part, options)
      if (!outcome.granted) {
        await Promise.all(grants.map(grant => release(grant.scope)))
        return outcome
      }
      if (outcome.lease) grants.push(outcome.lease)
    }
    return { granted: true, lease: grants[0] ?? null }
  }
  leases.release = async scope => { await Promise.all(parts(scope).map(release)) }
  leases.reconfirm = async (scope, options) => {
    if (scope === UNKNOWN_SCOPE) return unknown
    let first: LeaseOutcome | null = null
    for (const part of parts(scope)) {
      const conflict = leases.list().find(l => !l.holder.self && overlaps(part, l.scope))
      const outcome = conflict ? { granted: false, reason: 'held', holder: conflict.holder } as const : await reconfirm(part, options)
      if (!outcome.granted) return outcome
      first ??= outcome
    }
    return first ?? { granted: true, lease: null }
  }
  return () => { leases.acquire = acquire; leases.release = release; leases.reconfirm = reconfirm }
}
