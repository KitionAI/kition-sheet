import { useCallback, useEffect, useEffectEvent, useRef, useState, useSyncExternalStore } from 'react'
import { CommentMarker, IconButton, useFrameComments, useKitEditor, type KitCanvasView, type KitEditor } from '@kition/sdk/editor'
import { MessageSquarePlusIcon } from '@kition/tessera/icons/react'
import type { SheetInfo } from './sheet'
import type { KitCommentAnchor } from '@kition/sdk/protocol'
import { MARKER_TARGET, commentMarkers, hostAnchor, hostOwnsComments, hostReference, markerTarget, ownPlaces, selectionAnchor, toScreen, type CommentMarker as Marker, type Pins } from './commentAnchors'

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

type Visit = { anchor: KitCommentAnchor; finish: (found: boolean) => void }

/** A host thread uses the file's sheet name and A1 address, independent of a saved replica.
 * A workbook thread keeps the engine's own anchor. */
export function useCommentMarks(editor: KitEditor, state: SheetInfo | null, reveal: (rect: [number, number, number, number]) => void, views: ViewStore, restored: boolean) {
  const host = editor.host
  const hostComments = hostOwnsComments(host)
  const docRef = useRef(editor.session.doc)
  docRef.current = editor.session.doc
  const run = useCallback((command: string, params: Record<string, unknown>) => {
    const open = docRef.current
    return open ? open.execute(command, params) : Promise.reject(new Error('no workbook is open'))
  }, [])

  // The host may request a thread as soon as the connection opens. Wait for both the
  // saved view and the first canvas layout. Only the latest outstanding request may move it.
  const laidOut = useSyncExternalStore(views.subscribe, () => views.get() !== null)
  const pending = useRef<Visit | null>(null)
  const [visit, setVisit] = useState<Visit | null>(null)
  const [target, setTarget] = useState<{ sheet: string; active: string } | null>(null)
  useEffect(() => {
    if (!hostComments) return
    host.locateComments(async (anchors) => {
      if (!docRef.current) return anchors.map(() => false)
      const places = await ownPlaces(run, anchors.map(hostReference))
      return places.map(place => place.found === true)
    })
    if (!('onRevealComment' in host) || typeof host.onRevealComment !== 'function') return
    const stop = host.onRevealComment((anchor: KitCommentAnchor) => new Promise<boolean>(finish => {
      pending.current?.finish(false)
      pending.current = { anchor, finish }
      setTarget(null)
      setVisit(pending.current)
    }))
    return () => {
      stop()
      pending.current?.finish(false)
      pending.current = null
    }
  }, [host, hostComments, run])

  const selectAddress = useEffectEvent((request: Visit) => editor.session.inOrder(async () => {
    const doc = docRef.current
    if (!doc || pending.current !== request) return false
    const [place] = await ownPlaces(run, [hostReference(request.anchor)])
    const before = doc.info.inspected as SheetInfo
    if (before.editing || before.shapeEditing || !place.visible || !place.sheetId || !place.range) return false
    if (doc !== docRef.current || pending.current !== request) return false
    const selected = await editor.run('select.set', { sheet: place.sheetId, range: place.range }, { inOrder: true })
    const after = doc.info.inspected as SheetInfo
    if (!selected || doc !== docRef.current || pending.current !== request || after.sheetId !== place.sheetId) return false
    setTarget({ sheet: after.sheet, active: after.active })
    return true
  }))
  useEffect(() => {
    if (!visit || !restored || !laidOut) return
    void selectAddress(visit).catch(() => false).then(found => {
      if (pending.current !== visit) return
      pending.current = null
      setVisit(null)
      visit.finish(found)
    })
  }, [visit, restored, laidOut])

  // Each sheet restores its own scroll position first, including on a second visit.
  const scrollToCell = useEffectEvent(() => {
    if (state?.activeRect && state.sheet === target?.sheet && state.active === target.active) reveal(state.activeRect)
    setTarget(null)
  })
  useEffect(() => {
    if (!target) return
    const frame = requestAnimationFrame(() => scrollToCell())
    return () => cancelAnimationFrame(frame)
  }, [target])

  const anchor = async () => {
    try {
      if (!hostComments) return await selectionAnchor(run)
      // Keyboard events and pointer gestures can still be waiting to reach the worker.
      // The previous React render may name the cell before the last arrow key.
      return await editor.session.inOrder(async () => {
        const doc = docRef.current
        if (!doc) return null
        const { inspected } = await doc.refreshInfo()
        return doc === docRef.current ? hostAnchor(inspected as SheetInfo) : null
      })
    } catch {
      return null
    }
  }
  return { anchor, run }
}

/** Reading view has no Insert tab. After a grid click, offer New Comment beside the active cell. */
export function CellCommentButton({ views, pins, rect, dismiss }: { views: ViewStore; pins: Pins; rect: [number, number, number, number]; dismiss: () => void }) {
  const comments = useFrameComments()
  const { t } = useKitEditor()
  const view = useSyncExternalStore(views.subscribe, views.get)
  if (!view || !comments?.canComment) return null
  const [x0, y0, x1, y1] = rect
  if (x1 <= x0 || y1 <= y0) return null
  const start = toScreen(view, pins, x0, y0)
  const end = toScreen(view, pins, x1, y1)
  if (start.x >= view.width || start.y >= view.height) return null
  if ((x0 >= pins.left && end.x <= pins.left * view.zoom) || (y0 >= pins.top && end.y <= pins.top * view.zoom)) return null
  const left = end.x + 36 < view.width ? end.x + 4 : Math.max(0, start.x - 36)
  const top = Math.max(0, Math.min(start.y, view.height - 32))
  return (
    <div className="sheet-cell-comment" style={{ left, top }} onPointerDown={event => event.stopPropagation()}>
      <IconButton icon={MessageSquarePlusIcon} label={t('commonNewComment')} data-testid="sheet-cell-comment" onClick={() => {
        dismiss()
        comments.startNew()
      }} />
    </div>
  )
}

/**
 * The comment threads marked on the grid (KitCommon CM-C8, Tessera's cell corner), each at its
 * cell's top-right where the canvas draws the cell now. The frame opens a workbook thread and
 * notifies the host when its own thread is pressed.
 * The markers follow the threads, every change of the workbook (rows and columns inserted, deleted,
 * resized), and the sheet shown.
 */
export function CommentMarkers({ run, change, sheet, views, pins, label }: { run: (command: string, params: Record<string, unknown>) => Promise<string>; change: unknown; sheet: string | undefined; views: ViewStore; pins: Pins; label: (count: number) => string }) {
  const comments = useFrameComments()
  const hostThreads = comments?.hostThreads
  const fileThreads = comments?.threads
  const [markers, setMarkers] = useState<Marker[]>([])
  useEffect(() => {
    let current = true
    const threads = [
      ...(fileThreads ?? []).filter(thread => !thread.resolved).map(thread => ({
        source: 'file' as const, id: thread.id, anchor: thread.anchor as KitCommentAnchor, resolved: false, count: thread.comments.length,
      })),
      ...(hostThreads ?? []).filter(thread => !thread.resolved).map(thread => ({
        ...thread, source: 'host' as const, anchor: hostReference(thread.anchor),
      })),
    ]
    ownPlaces(run, threads.map((thread) => thread.anchor))
      .then((places) => {
        if (current) setMarkers(commentMarkers(threads, places))
      })
      .catch(() => {
        if (current) setMarkers([])
      })
    return () => {
      current = false
    }
  }, [change, sheet, fileThreads, hostThreads, run])
  const view = useSyncExternalStore(views.subscribe, views.get)
  if (!view || !markers.length || !comments) return null
  // A workbook thread and one or more host threads can share a cell and even an id.
  const offsets = new Map<string, number>()
  return (
    <>
      {markers.map((marker) => {
        const at = markerTarget(view, pins, marker)
        const props = marker.source === 'file'
          ? comments.markerProps(marker.id)
          : 'hostMarkerProps' in comments && typeof comments.hostMarkerProps === 'function' && comments.hostMarkerProps(marker.id)
        if (!at || !props) return null
        const corner = `${marker.x}:${marker.y}`
        const offset = offsets.get(corner) ?? 0
        offsets.set(corner, offset + MARKER_TARGET)
        return (
          <div
            key={`${marker.source}:${marker.id}`}
            className="sheet-comment-marker"
            style={{ left: at.left - offset, top: at.top, width: MARKER_TARGET, height: MARKER_TARGET }}
            data-testid="sheet-comment-marker"
            data-thread={marker.id}
            data-source={marker.source}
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
