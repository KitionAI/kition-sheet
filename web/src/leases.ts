import type { AxisMove } from '@kition/base/protocol'
import { useEffect, useMemo, useRef } from 'react'
import { kitLeases, type HostConnection, type KitSession } from '@kition/base/editor'
import type { SheetInfo } from './sheet'
import { commandTarget, EditLease, gridLeases, type Target, type Translate } from './leaseGuard'

export { agentLeaseScope } from './leaseGuard'

type Session = KitSession<SheetInfo>

export function useLeaseMoves() {
  const active = useRef<EditLease | null>(null)
  return useMemo(() => ({ active, remoteAxisMoves: (moves: readonly AxisMove[]) => active.current?.move(moves) }), [])
}

export function useLeasedSession(host: HostConnection, session: Session, moves: ReturnType<typeof useLeaseMoves>, t: Translate): Session {
  // The SDK accepts opaque scope strings. Use the same grid intersection rule
  // for a person's gesture and an agent step sharing this lease client.
  useEffect(() => {
    return gridLeases(kitLeases(host))
  }, [host])
  const doc = session.doc
  const translate = useRef(t)
  translate.current = t
  const guard = useMemo(() => doc && !host.readOnly && host.init.capabilities.includes('lease') ? new EditLease(host, kitLeases(host), doc, (key, params) => translate.current(key, params)) : null, [host, doc])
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
