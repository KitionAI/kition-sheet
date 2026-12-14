import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { CommentMarker, useFrameComments, type KitCanvasView, type KitEngine } from '@kition/sdk/editor'
import type { KitCommentAnchor } from '@kition/sdk/protocol'
import { MARKER_TARGET, commentMarkers, markerTarget, ownPlaces, selectionAnchor, type CommentMarker as Marker, type Pins } from './commentAnchors'

/** The canvas's view, for the markers only (the editor around them does not re-render on a scroll). */
export function createViewStore() {
  let view: KitCanvasView | null = null
  const listeners = new Set<() => void>()
  return {
    get: () => view,
    set: (next: KitCanvasView) => {
      view = next
      for (const listener of listeners) listener()
    },
    subscribe: (listener: () => void) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
  }
}
export type ViewStore = ReturnType<typeof createViewStore>

/**
 * The engine behind the comment markers, and the selection's anchor that names a new thread (the
 * engine's, `commentAnchors.ts`). Comments are the workbook's own threads on every host (Q3).
 */
export function useCommentMarks(doc: KitEngine | null) {
  const docRef = useRef(doc)
  docRef.current = doc
  const run = useCallback((command: string, params: Record<string, unknown>) => {
    const open = docRef.current
    return open ? open.execute(command, params) : Promise.reject(new Error('no workbook is open'))
  }, [])
  const anchor = useCallback(async () => {
    try {
      return await selectionAnchor(run)
    } catch {
      return null
    }
  }, [run])

  return { anchor, run }
}

/**
 * The comment threads marked on the grid (KitCommon CM-C8, Tessera's cell corner), each at its
 * cell's top-right where the canvas draws the cell now: the workbook's own (the editor frame's
 * `comment.list`). Pressing one opens the thread in the comments panel.
 * The markers follow the threads, every change of the workbook (rows and columns inserted, deleted,
 * resized), and the sheet shown: `change` is the workbook's revision, which moving the selection
 * does not change, so clicking and moving the cursor do not place them again. Only open threads
 * are placed (a resolved thread has no marker).
 */
export function CommentMarkers({ run, change, sheet, views, pins, label }: { run: (command: string, params: Record<string, unknown>) => Promise<string>; change: unknown; sheet: string | undefined; views: ViewStore; pins: Pins; label: (count: number) => string }) {
  const comments = useFrameComments()
  const own = comments?.threads
  const [markers, setMarkers] = useState<Marker[]>([])
  useEffect(() => {
    let current = true
    const ownThreads = (own ?? [])
      .filter((thread) => !thread.resolved)
      .map((thread) => ({ id: thread.id, anchor: thread.anchor as KitCommentAnchor, resolved: thread.resolved, count: thread.comments.length }))
    ownPlaces(run, ownThreads.map((thread) => thread.anchor))
      .then((places) => {
        if (current) setMarkers(commentMarkers(ownThreads, places))
      })
      .catch(() => {
        if (current) setMarkers([])
      })
    return () => {
      current = false
    }
  }, [change, sheet, own, run])
  const view = useSyncExternalStore(views.subscribe, views.get)
  if (!view || !markers.length || !comments) return null
  return (
    <>
      {markers.map((marker) => {
        const at = markerTarget(view, pins, marker)
        const props = comments.markerProps(marker.thread)
        if (!at || !props) return null
        return (
          <div
            key={marker.thread}
            className="sheet-comment-marker"
            style={{ left: at.left, top: at.top, width: MARKER_TARGET, height: MARKER_TARGET }}
            data-testid="sheet-comment-marker"
            data-thread={marker.thread}
            onPointerDown={(event) => event.stopPropagation()}
            // The whole target opens the thread, not only the corner the marker draws.
            onClick={(event) => {
              if (event.target === event.currentTarget) event.currentTarget.querySelector('button')?.click()
            }}
          >
            <CommentMarker {...props} label={label(marker.count)} />
          </div>
        )
      })}
    </>
  )
}
