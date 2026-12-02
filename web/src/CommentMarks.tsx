import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import { MessageSquarePlusIcon as MessageSquarePlus } from '@kition/tessera/icons/react'
import { CommandGroupButtons, CommentMarker, RibbonButton, RibbonGroup, toast, useFrameComments, useKitEditor, type HostConnection, type KitCanvasView, type KitEngine } from '@kition/sdk/editor'
import type { KitCommentAnchor } from '@kition/sdk/protocol'
import { MARKER_TARGET, commentMarkers, commentPlaces, hostCommenting, markerTarget, ownPlaces, refusalReason, selectionAnchor, type CommentMarker as Marker, type Pins } from './commentAnchors'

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
 * Where the host keeps threads itself (`commentAnchors.ts`): New Comment for the selected cells goes
 * to it, and it asks whether its anchors are in the workbook (`comments/locate`). The selection's
 * anchor (the engine's, by the replica's objects) names a new thread in either case.
 */
export function useCommentMarks(host: HostConnection, doc: KitEngine | null, failed: string) {
  const { marks, creates } = hostCommenting(host)
  const docRef = useRef(doc)
  docRef.current = doc
  const run = useCallback((command: string, params: Record<string, unknown>) => {
    const open = docRef.current
    return open ? open.execute(command, params) : Promise.reject(new Error('no workbook is open'))
  }, [])

  // `comments/locate`: whether each anchor is in the workbook now.
  useEffect(() => {
    if (!marks) return
    host.locateComments(async (anchors) => (docRef.current ? (await commentPlaces(run, anchors)).map((place) => place.found === true) : anchors.map(() => false)))
  }, [host, marks, run])

  const [busy, setBusy] = useState(false)
  // New Comment in a host that keeps threads: the host takes the selection's anchor and asks for
  // the text itself; the person cancelling there is no error.
  const create = useCallback(async () => {
    if (busy) return
    setBusy(true)
    try {
      const anchor = await selectionAnchor(run)
      await host.service('comment.create', { anchor })
    } catch (error) {
      if (refusalReason(error) !== 'cancelled') toast('error', failed, error instanceof Error ? error.message : String(error))
    } finally {
      setBusy(false)
    }
  }, [busy, failed, host, run])
  const anchor = useCallback(async () => {
    try {
      return await selectionAnchor(run)
    } catch {
      return null
    }
  }, [run])

  return { marks, creates, create, busy, anchor, run }
}

/**
 * The comment threads marked on the grid (KitCommon CM-C8, Tessera's cell corner), each at its
 * cell's top-right where the canvas draws the cell now: the workbook's own (the editor frame's
 * `comment.list`) and, where the host keeps threads itself, the host's. Pressing one opens the
 * thread: the workbook's own in the comments panel, a host's in the host (`comments/activated`).
 * The markers follow the threads, every change of the workbook (rows and columns inserted, deleted,
 * resized), and the sheet shown.
 */
export function CommentMarkers({ marks, run, change, sheet, views, pins, onHost, label }: { marks: boolean; run: (command: string, params: Record<string, unknown>) => Promise<string>; change: unknown; sheet: string | undefined; views: ViewStore; pins: Pins; onHost: (thread: string) => void; label: (count: number) => string }) {
  const comments = useFrameComments()
  const own = comments?.threads
  const kept = comments?.hostThreads
  const [markers, setMarkers] = useState<Marker[]>([])
  useEffect(() => {
    let current = true
    const ownThreads = (own ?? []).map((thread) => ({ id: thread.id, anchor: thread.anchor as KitCommentAnchor, resolved: thread.resolved, count: thread.comments.length }))
    const hostThreads = marks ? (kept ?? []) : []
    Promise.all([ownPlaces(run, ownThreads.map((thread) => thread.anchor)), commentPlaces(run, hostThreads.map((thread) => thread.anchor))])
      .then(([mine, theirs]) => {
        if (current) setMarkers([...commentMarkers(ownThreads, mine), ...commentMarkers(hostThreads, theirs)])
      })
      .catch(() => {
        if (current) setMarkers([])
      })
    return () => {
      current = false
    }
  }, [marks, change, sheet, own, kept, run])
  const hostIds = useMemo(() => new Set((kept ?? []).map((thread) => thread.id)), [kept])
  const view = useSyncExternalStore(views.subscribe, views.get)
  if (!view || !markers.length || !comments) return null
  return (
    <>
      {markers.map((marker) => {
        const at = markerTarget(view, pins, marker)
        const host = hostIds.has(marker.thread)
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
            onClick={() => (host ? onHost(marker.thread) : props.onPress?.({} as never))}
          >
            <CommentMarker {...props} label={label(marker.count)} {...(host ? { onPress: () => onHost(marker.thread) } : {})} />
          </div>
        )
      })}
    </>
  )
}

/** Review › Comments in a host that keeps comments: New Comment goes to the host; the file's own comment commands stay. */
export function HostCommentGroup({ onCreate, busy }: { onCreate: () => void; busy: boolean }) {
  const { phrase: p, session } = useKitEditor()
  return (
    <RibbonGroup label={p('Comments')} icon={MessageSquarePlus}>
      <RibbonButton icon={MessageSquarePlus} size="large" label={p('New Comment')} disabled={busy || !session.doc} onClick={onCreate} data-testid="sheet-host-comment" primary />
      <CommandGroupButtons path="Review/Comments" exclude={['comment.add']} />
    </RibbonGroup>
  )
}
