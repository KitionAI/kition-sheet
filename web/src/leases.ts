import { useEffect, useMemo } from 'react'
import { withObjectLease, type HostConnection, type KitEngine, type KitSession } from '@kition/sdk/editor'
import type { SheetInfo } from './sheet'

type Session = KitSession<SheetInfo>
type Params = Record<string, unknown>
type Target = { kind: 'sheet' | 'edit' | 'range' | 'object' | 'pointer'; [key: string]: unknown }

function commandTarget(command: string, params: Params): Target | null {
  if (/^(row|column)\.(insert|delete)|^sheet\.(insert|rename|delete|move|copy)|^data\.sort/.test(command)) return { ...params, kind: 'sheet' }
  if (/^(drawing|shape|image|chart|arrange)\./.test(command) && !/\.(get|list|inspect|state)$/.test(command)) return { ...params, kind: 'object' }
  if (/^editor\.(formula|preedit|editText|beginEdit|acceptFunction)$/.test(command)) return { ...params, kind: 'edit' }
  if (/^(cell|format|range|edit)\./.test(command) && !/\.(get|inspect|list|copy|find|selectAll|undo|redo|state|stats)$/.test(command)) return { ...params, kind: 'range' }
  return null
}

const scopeOf = (doc: KitEngine, target: Target) => doc.invoke<string | null>('collaborationScope', JSON.stringify(target))
export function agentLeaseScope(command: string, params: Params, doc: KitEngine) {
  const target = commandTarget(command, params)
  return target ? scopeOf(doc, target) : null
}

/** A gesture or a cell edit spans several tool calls. Resolve its callback on commit,
 * Escape, close or deletion, keeping the host grant across intermediate keystrokes. */
class EditLease {
  private tail = Promise.resolve()
  private held: { scope: string; end: () => void; released: Promise<unknown> } | null = null
  private closed = false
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
    if (!shown.editing && !shown.shapeEditing) await this.release()
  }

  private async acquire(scope: string) {
    if (this.held?.scope === scope) return true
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
  return useMemo(() => {
    if (!guard) return session
    const run: Session['run'] = (command, params = {}, ...rest) =>
      guard.dispatch(commandTarget(command, params), () => session.run(command, params, ...rest), false)
    const tool: Session['tool'] = <R,>(name: Parameters<Session['tool']>[0], args: unknown[] = [], settled = false) => {
      let target: Target | null = null
      let gesture = false
      if (name === 'pointer') {
        const p = JSON.parse(String(args[0]))
        if (p.action === 'move') return session.tool<R>(name, args, settled)
        gesture = p.action === 'down' || p.action === 'drag'
        if (p.action === 'down' || p.action === 'doubleClick') target = { ...p, kind: p.action === 'doubleClick' || p.clicks >= 2 ? 'edit' : 'pointer' }
      } else if (name === 'toolText' || name === 'toolPreedit' || (name === 'toolKey' && ['F2','Backspace','Delete'].includes(String(args[0])))) {
        target = { kind: 'edit' }
      } else if (name !== 'toolKey') {
        return session.tool<R>(name, args, settled)
      }
      return guard.dispatch(target, () => session.tool<R>(name, args, settled), gesture)
    }
    return { ...session, run, tool }
  }, [guard, session])
}
