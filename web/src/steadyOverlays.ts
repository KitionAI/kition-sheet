/**
 * The engine tool's overlays kept when they have not changed.
 * kit-editor draws the canvas again whenever the tool's decoration is a new function, which it is
 * after every answer of the engine tool: a click drew the grid four times (after the hover, the
 * press, the release and the state read after the change) though the selection's frame changed
 * once. Here the new decoration is drawn on a stand-in context that only records what it would
 * draw; when that is what the one shown draws, the one shown stays and the canvas draws nothing
 * again.
 *
 * The session's tool function is left as it is: kit-editor keys the order of commands behind the
 * tool's queued keys on it (Cmd+B after Shift+arrows in the cell being typed).
 */
import { useMemo, useRef } from 'react'
import type { RasterDecoration } from '@kition/base/editor'

/** What `decorate` draws, as a string: its calls and settings on a recording context. */
export function drawnBy(decorate: RasterDecoration): string {
  const calls: unknown[] = []
  class RecordedPath {
    d: string
    constructor(d?: unknown) {
      this.d = typeof d === 'string' ? d : ''
    }
  }
  const shown = (value: unknown) => (value instanceof RecordedPath ? `path:${value.d}` : value)
  const context = new Proxy({} as CanvasRenderingContext2D, {
    get(_, name) {
      if (name === 'measureText') return (text: unknown) => ({ width: String(text).length })
      if (name === 'getTransform') return () => ({ a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 })
      if (name === 'getLineDash') return () => []
      return (...args: unknown[]) => calls.push([String(name), args.map(shown)])
    },
    set(_, name, value) {
      calls.push(['=', String(name), value])
      return true
    },
  })
  const Native = window.Path2D
  window.Path2D = RecordedPath as unknown as typeof Path2D
  try {
    decorate(context, (x, y) => ({ x, y }), { x: 0, y: 0, zoom: 1, width: 4096, height: 4096 } as Parameters<RasterDecoration>[2])
  } catch {
    // Something this stand-in cannot draw: counted as changed.
    calls.push(['failed', Math.random()])
  } finally {
    window.Path2D = Native
  }
  return JSON.stringify(calls)
}

/** `tools` with its decoration kept while it draws what the one shown draws. */
export function useSteadyDecoration<T extends { decorate: RasterDecoration | null }>(tools: T): T {
  const kept = useRef<{ drawn: string; decorate: RasterDecoration } | null>(null)
  const decorate = useMemo(() => {
    if (!tools.decorate) {
      kept.current = null
      return null
    }
    const drawn = drawnBy(tools.decorate)
    if (kept.current?.drawn === drawn) return kept.current.decorate
    kept.current = { drawn, decorate: tools.decorate }
    return tools.decorate
  }, [tools.decorate])
  return useMemo(() => (decorate === tools.decorate ? tools : { ...tools, decorate }), [tools, decorate])
}
