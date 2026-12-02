import { moveRectangle, type AxisMove } from '@kition/sdk/protocol'
import { useEffect, useMemo, useRef } from 'react'
import { kitLeases, type HostConnection, type KitEngine, type KitSession } from '@kition/sdk/editor'
import type { SheetInfo } from './sheet'

type Session = KitSession<SheetInfo>
type Params = Record<string, unknown>
type Target = { kind: 'sheet' | 'edit' | 'range' | 'object' | 'pointer' | 'release' | 'key' | 'write'; [key: string]: unknown }

function commandTarget(command: string, params: Params): Target | null {
  if (params.peek === true) return null
  const target = { ...params, command }
  if (/^sheet\.(insert|rename|delete|move|copy|hide|unhide)$/.test(command)) return { ...target, kind: 'sheet' }
  if (/^(drawing|object|shape|image|chart|arrange|ink)\./.test(command) && !/\.(get|list|inspect|describe|state)$/.test(command)) return { ...target, kind: 'object' }
  if (/^(editor\.(formula|preedit|editText|insertText|validation|acceptFunction|cycleReference)|edit\.beginEdit|command\.runLine|formula\.insertFunction)$/.test(command)) return { ...target, kind: 'edit' }
  if (/^(cell|format|range|edit|paste|fill)\./.test(command) && !/\.(get|inspect|list|copy|find|selectAll|undo|redo|state|stats|goTo)$/.test(command)) return { ...target, kind: 'range' }
  // The engine's command catalogue distinguishes remaining workbook edits from queries.
  return { ...target, kind: 'write' }
}

const scopeOf = (doc: KitEngine, target: Target) => doc.invoke<string | null>('collaborationScope', JSON.stringify(target))
export function agentLeaseScope(command: string, params: Params, doc: KitEngine) {
  const target = commandTarget(command, params)
  return target ? scopeOf(doc, target) : null
}

type GridScope = { type: 'range' | 'item' | 'sheet'; sheet: string; rows?: [number, number]; cols?: [number, number]; id?: string }

function overlaps(first: string, second: string) {
  if (first === second || first === '*' || second === '*') return true
  if (!first.startsWith('{') || !second.startsWith('{')) return false
  try {
    const a: GridScope = JSON.parse(first)
    const b: GridScope = JSON.parse(second)
    if (a.type === 'sheet' && b.type === 'sheet') return true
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
class EditLease {
  private tail = Promise.resolve()
  private held: string | null = null
  private closed = false
  private gesture = false
  constructor(private host: HostConnection, private doc: KitEngine) {}

  private async release() {
    const held = this.held
    this.held = null
    if (held) await kitLeases(this.host).release(held)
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

  private async acquire(scope: string) {
    if (this.held === scope) return true
    const leases = kitLeases(this.host)
    const outcome = await leases.acquire(scope)
    if (!outcome.granted) {
      if (outcome.reason === 'held') this.host.notify({
        level: 'info', title: outcome.holder ? `${outcome.holder.name} is editing this object` : 'This object is being edited',
        ...(outcome.holder?.color && { color: outcome.holder.color }),
      })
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
        if (scope && !await this.acquire(scope)) {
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

export function useLeaseMoves() {
  const active = useRef<EditLease | null>(null)
  return useMemo(() => ({ active, remoteAxisMoves: (moves: readonly AxisMove[]) => active.current?.move(moves) }), [])
}

export function useLeasedSession(host: HostConnection, session: Session, moves: ReturnType<typeof useLeaseMoves>): Session {
  // The SDK accepts opaque scope strings. Use the same grid intersection rule
  // for a person's gesture and an agent step sharing this lease client.
  useEffect(() => {
    const leases = kitLeases(host)
    const { acquire, release } = leases
    const parts = (scope: string): string[] => scope.startsWith('[') ? JSON.parse(scope) : [scope]
    leases.acquire = async (scope, options) => {
      if (!scope) return acquire(scope, options)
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
    return () => { leases.acquire = acquire; leases.release = release }
  }, [host])
  const doc = session.doc
  const guard = useMemo(() => doc && !host.readOnly && host.init.capabilities.includes('lease') ? new EditLease(host, doc) : null, [host, doc])
  useEffect(() => {
    moves.active.current = guard
    return () => { moves.active.current = null; guard?.close() }
  }, [guard, moves])
  const editing = session.state?.editing || session.state?.shapeEditing
  useEffect(() => {
    if (editing === false) void guard?.afterRefresh()
  }, [guard, editing])
  const { run: unguardedRun, tool: unguardedTool } = session
  const calls = useMemo(() => {
    if (!guard) return null
    const run: Session['run'] = (command, params = {}, ...rest) =>
      guard.dispatch(commandTarget(command, params), () => unguardedRun(command, params, ...rest), false)
    const tool: Session['tool'] = <R,>(name: Parameters<Session['tool']>[0], args: unknown[] = [], settled = false) => {
      let target: Target | null = null
      let gesture = false
      let cancel: (() => Promise<unknown>) | undefined
      if (name === 'pointer') {
        const p = JSON.parse(String(args[0]))
        if (p.action === 'move') return unguardedTool<R>(name, args, settled)
        gesture = p.action === 'down' || p.action === 'drag'
        if (p.action === 'up') {
          target = { ...p, kind: 'release' }
          cancel = () => unguardedTool('toolKey', ['Escape', '{}', p.zoom], true)
        }
        if (p.action === 'down' || p.action === 'doubleClick') target = { ...p, kind: p.action === 'doubleClick' || p.clicks >= 2 ? 'edit' : 'pointer' }
      } else if (name === 'toolText' || name === 'toolPreedit' || (name === 'toolKey' && ['F2', 'Backspace', 'Delete', 'Enter', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(String(args[0])))) {
        target = name === 'toolKey' ? { kind: 'key', key: args[0] } : { kind: 'edit' }
      } else if (name !== 'toolKey') {
        return unguardedTool<R>(name, args, settled)
      }
      return guard.dispatch(target, () => unguardedTool<R>(name, args, settled), gesture, cancel)
    }
    return { run, tool }
  }, [guard, unguardedRun, unguardedTool])
  return calls ? { ...session, ...calls } : session
}
