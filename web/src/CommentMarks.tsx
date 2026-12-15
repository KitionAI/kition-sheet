import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { CommentMarker, useFrameComments, type KitCanvasView, type KitEngine } from '@kition/sdk/editor'
import type { KitCommentAnchor } from '@kition/sdk/protocol'
import { MARKER_TARGET, commentMarkers, markerTarget, noteBoxRect, noteColor, noteRunStyle, noteShows, ownPlaces, selectionAnchor, toScreen, type CommentMarker as Marker, type NoteLook, type Pins } from './commentAnchors'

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
/** A note or thread as its box or preview shows it: its first comment, its replies, where its cell is, a note's look from the file. */
type Shown = { id: string; note: boolean; shown: boolean; text: string; replies: number; x: number; y: number; look?: NoteLook }

/** The open notes and threads of the active sheet, with their cell's top-right corner (`comment.list`). */
async function shownThreads(run: (command: string, params: Record<string, unknown>) => Promise<string>): Promise<Shown[]> {
  type Listed = { id: string; resolved?: boolean; note?: boolean; shown?: boolean; anchor: KitCommentAnchor; comments?: Array<{ body?: string }> }
  let list: Listed[] = []
  try {
    const parsed = JSON.parse(await run('comment.list', {}))
    list = Array.isArray(parsed) ? (parsed as Listed[]).filter((thread) => !thread.resolved) : []
  } catch {
    return []
  }
  const places = await ownPlaces(run, list.map((thread) => thread.anchor))
  const out: Shown[] = []
  list.forEach((thread, index) => {
    // A thread about a range previews at its own cell.
    const area = places[index]?.found && places[index]?.active ? (places[index]?.cell ?? places[index]?.area) : undefined
    if (!area) return
    const comments = thread.comments ?? []
    // The cell's top-right corner, in document pixels (an area is in points).
    out.push({ id: thread.id, note: thread.note === true, shown: thread.shown === true, text: comments[0]?.body ?? '', replies: Math.max(0, comments.length - 1), x: ((area.x + area.width) * 4) / 3, y: (area.y * 4) / 3, look: places[index]?.note })
  })
  return out
}

export function CommentMarkers({ run, change, sheet, views, pins, label, notesShown = false, repliesLabel }: { run: (command: string, params: Record<string, unknown>) => Promise<string>; change: unknown; sheet: string | undefined; views: ViewStore; pins: Pins; label: (count: number) => string; notesShown?: boolean; repliesLabel?: (count: number) => string }) {
  const comments = useFrameComments()
  const own = comments?.threads
  const [markers, setMarkers] = useState<Marker[]>([])
  // Notes shown on the grid (by themselves, or all of them) and the hovered marker's preview.
  const [shown, setShown] = useState<Shown[]>([])
  const [hovered, setHovered] = useState<string | null>(null)
  useEffect(() => {
    let current = true
    shownThreads(run)
      .then((all) => {
        if (current) setShown(all)
      })
      .catch(() => {
        if (current) setShown([])
      })
    return () => {
      current = false
    }
  }, [change, sheet, own, run])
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
  if (!view) return null
  const boxes = shown.filter((thread) => (thread.note ? noteShows(thread, notesShown, hovered === thread.id) : hovered === thread.id))
  return (
    <>
      {boxes.map((thread) => {
        // A note's box where the file places it, with its colours and runs; else the default box.
        const look = thread.note ? thread.look : undefined
        const rect = noteBoxRect(view, pins, thread, look?.box)
        if (rect.left >= view.width || rect.top >= view.height || rect.left + rect.width <= 0 || rect.top + rect.height <= 0) return null
        const fill = noteColor(look?.fill)
        const stroke = noteColor(look?.stroke)
        return (
          <div
            key={`box-${thread.id}`}
            className={thread.note ? 'sheet-note-box' : 'sheet-comment-preview'}
            style={{
              left: rect.left,
              top: rect.placed ? rect.top : Math.max(0, rect.top),
              width: rect.width,
              ...(rect.placed ? { height: rect.height } : { minHeight: rect.height }),
              fontSize: 11 * view.zoom,
              ...(fill ? { background: fill } : {}),
              ...(stroke ? { borderColor: stroke } : {}),
            }}
            data-testid={thread.note ? 'sheet-note-box' : 'sheet-comment-preview'}
            data-thread={thread.id}
            data-placed={rect.placed ? 'file' : undefined}
          >
            {look?.runs?.length
              ? look.runs.map((run, index) => (
                  <span key={index} style={noteRunStyle(run, view.zoom)}>
                    {run.text}
                  </span>
                ))
              : thread.text}
            {!thread.note && thread.replies > 0 && repliesLabel ? <div className="sheet-comment-preview-replies">{repliesLabel(thread.replies)}</div> : null}
          </div>
        )
      })}
      {comments && markers.map((marker) => {
        // A thread about a range: the range outlined while its thread is hovered or selected.
        if (!marker.range || (hovered !== marker.thread && !comments.markerProps(marker.thread)?.selected)) return null
        const at = toScreen(view, pins, marker.range.x, marker.range.y)
        return (
          <div
            key={`range-${marker.thread}`}
            className="sheet-comment-range"
            style={{ left: at.x, top: at.y, width: marker.range.width * view.zoom, height: marker.range.height * view.zoom }}
            data-testid="sheet-comment-range"
            data-thread={marker.thread}
          />
        )
      })}
      {comments && markers.map((marker) => {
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
            // Hovered, a note shows and a thread's first comment previews.
            onPointerEnter={() => setHovered(marker.thread)}
            onPointerLeave={() => setHovered((was) => (was === marker.thread ? null : was))}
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
