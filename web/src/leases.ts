import { useEffect, useMemo } from 'react'
import { kitLeases, withObjectLease, type HostConnection, type KitEngine, type KitSession } from '@kition/sdk/editor'
import type { SheetInfo } from './sheet'

type Session = KitSession<SheetInfo>
type Params = Record<string, unknown>
type Target = { kind: 'sheet' | 'edit' | 'range' | 'object' | 'pointer' | 'key' | 'write'; [key: string]: unknown }

function commandTarget(command: string, params: Params): Target | null {
  if (params.peek === true) return null
  const target = { ...params, command }
  if (/^(row|column|cell)\.(insert|delete)$|^sheet\.(insert|rename|delete|move|copy)$|^data\.sort/.test(command)) return { ...target, kind: 'sheet' }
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
  private held: { scope: string; end: () => void; released: Promise<unknown> } | null = null
  private closed = false
  private gesture = false
  constructor(private host: HostConnection, private doc: KitEngine) {}

  private async release() {
    const held = this.held
    this.held = null
    held?.end()
    await held?.released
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
    if (this.held?.scope === scope) return true
    const conflict = kitLeases(this.host).list().find(lease => !lease.holder.self && overlaps(scope, lease.scope))
    if (conflict) {
      // The shared helper displays the named holder of the intersecting scope.
      await withObjectLease(this.host, conflict.scope, () => {})
      return false
    }
    let granted!: (ok: boolean) => void
    const ready = new Promise<boolean>(resolve => { granted = resolve })
    let end!: () => void
    const editing = new Promise<void>(resolve => { end = resolve })
    const released = withObjectLease(this.host, scope, async () => {
      granted(true)
      await editing
    }).then(result => { if (!result.granted) granted(false) }, () => granted(false))
    if (!await ready) return false
    if (this.closed) { end(); return false }
    await this.release()
    this.held = { scope, end, released }
    return true
  }

  dispatch<T>(target: Target | null, action: () => Promise<T | null>, gesture: boolean) {
    const run = async () => {
      if (this.closed) return null
      if (target) {
        const scope = await scopeOf(this.doc, target)
        if (scope && !await this.acquire(scope)) return null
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

export function useLeasedSession(host: HostConnection, session: Session): Session {
  const doc = session.doc
  const guard = useMemo(() => doc && !host.readOnly && host.init.capabilities.includes('lease') ? new EditLease(host, doc) : null, [host, doc])
  useEffect(() => () => guard?.close(), [guard])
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
      if (name === 'pointer') {
        const p = JSON.parse(String(args[0]))
        if (p.action === 'move') return unguardedTool<R>(name, args, settled)
        gesture = p.action === 'down' || p.action === 'drag'
        if (p.action === 'down' || p.action === 'doubleClick') target = { ...p, kind: p.action === 'doubleClick' || p.clicks >= 2 ? 'edit' : 'pointer' }
      } else if (name === 'toolText' || name === 'toolPreedit' || (name === 'toolKey' && ['F2', 'Backspace', 'Delete', 'Enter', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(String(args[0])))) {
        target = name === 'toolKey' ? { kind: 'key', key: args[0] } : { kind: 'edit' }
      } else if (name !== 'toolKey') {
        return unguardedTool<R>(name, args, settled)
      }
      return guard.dispatch(target, () => unguardedTool<R>(name, args, settled), gesture)
    }
    return { run, tool }
  }, [guard, unguardedRun, unguardedTool])
  return calls ? { ...session, ...calls } : session
}
