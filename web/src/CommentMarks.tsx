import { Fragment, useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { Popover, PopoverAnchor, PopoverContent } from '@kition/tessera/ui'
import { CommentMarker, orphansOf, useFrameComments, type KitCanvasView, type KitEngine } from '@kition/base/editor'
import type { KitCommentAnchor } from '@kition/base/protocol'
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

/** A note or thread as its box or preview shows it: its first comment, its replies, where its cell is, a note's look from the file. */
type Shown = { id: string; note: boolean; shown: boolean; text: string; replies: number; x: number; y: number; look?: NoteLook }

/** No thread without a cell. */
const NONE: ReadonlySet<string> = new Set()

/**
 * The open notes and threads of the active sheet, with their cell's top-right corner (`comment.list`),
 * and the threads whose cells were deleted (`orphans`), which the comments panel alone shows.
 */
async function shownThreads(run: (command: string, params: Record<string, unknown>) => Promise<string>): Promise<{ shown: Shown[]; orphans: ReadonlySet<string> }> {
  type Listed = { id: string; resolved?: boolean; note?: boolean; shown?: boolean; anchor: KitCommentAnchor; comments?: Array<{ body?: string }> }
  let list: Listed[] = []
  let orphans = NONE
  try {
    const parsed: unknown = JSON.parse(await run('comment.list', {}))
    orphans = orphansOf(parsed)
    list = Array.isArray(parsed) ? (parsed as Listed[]).filter((thread) => !thread.resolved && !orphans.has(thread.id)) : []
  } catch {
    return { shown: [], orphans: NONE }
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
  return { shown: out, orphans }
}

/**
 * The comment threads marked on the grid (KitCommon CM-C8, Tessera's cell corner), each at its
 * cell's top-right where the canvas draws the cell now: the workbook's own (the editor frame's
 * `comment.list`). Pressing one shows its thread: beside the thread's cells when the frame's
 * markers show threads (`markers: 'kit'`), else in the comments panel.
 * The markers follow the threads, every change of the workbook (rows and columns inserted, deleted,
 * resized), and the sheet shown: `change` is the workbook's revision, which moving the selection
 * does not change, so clicking and moving the cursor do not place them again. Open threads are
 * placed, and a resolved one only while it is selected (in the panel). The cells a comment being
 * written goes on are marked (dashed) until it is sent or cancelled.
 */
export function CommentMarkers({ run, change, sheet, views, pins, label, notesShown = false, repliesLabel }: { run: (command: string, params: Record<string, unknown>) => Promise<string>; change: unknown; sheet: string | undefined; views: ViewStore; pins: Pins; label: (count: number) => string; notesShown?: boolean; repliesLabel?: (count: number) => string }) {
  const comments = useFrameComments()
  const own = comments?.threads
  const selected = comments?.selected ?? null
  const [markers, setMarkers] = useState<Marker[]>([])
  // Each marked thread's cells (its range, or its cell), in document pixels: a thread shown beside
  // its marker is placed beside them, so that it covers none of them.
  const [areas, setAreas] = useState<ReadonlyMap<string, Rect>>(new Map())
  // Notes shown on the grid (by themselves, or all of them) and the hovered marker's preview.
  const [shown, setShown] = useState<Shown[]>([])
  // The threads whose cells were deleted: the cell their anchor names now is another.
  const [orphans, setOrphans] = useState(NONE)
  const [hovered, setHovered] = useState<string | null>(null)
  // The thread shown beside its marker (when the frame's markers show threads, `markers: 'kit'`).
  const [opened, setOpened] = useState<string | null>(null)
  // The cells a comment being written goes on (the new thread's field's place, fixed when New
  // Comment was pressed): marked while it is written, wherever the person scrolls or selects.
  const writing = comments?.shown ? ((comments.panelProps.newThread as KitCommentAnchor | null | undefined)?.label ?? null) : null
  const [pending, setPending] = useState<Rect | null>(null)
  useEffect(() => {
    let current = true
    shownThreads(run)
      .then((all) => {
        if (!current) return
        setShown(all.shown)
        setOrphans((held) => (held.size === 0 && all.orphans.size === 0 ? held : all.orphans))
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
    // Open threads, and a resolved one while it is selected (in the panel).
    const ownThreads = (own ?? [])
      .filter((thread) => (!thread.resolved || thread.id === selected) && !orphans.has(thread.id))
      .map((thread) => ({ id: thread.id, anchor: thread.anchor as KitCommentAnchor, resolved: thread.resolved, count: thread.comments.length }))
    ownPlaces(run, ownThreads.map((thread) => thread.anchor))
      .then((places) => {
        if (!current) return
        setMarkers(commentMarkers(ownThreads, places, selected))
        const found = new Map<string, Rect>()
        ownThreads.forEach((thread, index) => {
          const area = places[index]?.found && places[index]?.active ? places[index]?.area : undefined
          if (area) found.set(thread.id, pixels(area))
        })
        setAreas(found)
      })
      .catch(() => {
        if (current) setMarkers([])
      })
    return () => {
      current = false
    }
  }, [change, sheet, own, run, selected, orphans])
  useEffect(() => {
    let current = true
    if (!writing) {
      setPending(null)
      return undefined
    }
    ownPlaces(run, [{ label: writing }])
      .then(([place]) => {
        if (current) setPending(place?.found && place.active && place.area ? pixels(place.area) : null)
      })
      .catch(() => {
        if (current) setPending(null)
      })
    return () => {
      current = false
    }
  }, [writing, change, sheet, run])
  const view = useSyncExternalStore(views.subscribe, views.get)
  if (!view) return null
  const boxes = shown.filter((thread) => opened !== thread.id && (thread.note ? noteShows(thread, notesShown, hovered === thread.id) : hovered === thread.id))
  const onCanvas = (rect: Rect) => {
    const at = toScreen(view, pins, rect.x, rect.y)
    return { left: at.x, top: at.y, width: rect.width * view.zoom, height: rect.height * view.zoom }
  }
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
      {pending ? <div className="sheet-comment-pending" style={onCanvas(pending)} data-testid="sheet-comment-pending" /> : null}
      {comments && markers.map((marker) => {
        // A thread about a range: the range outlined while its thread is hovered or selected.
        if (!marker.range || (hovered !== marker.thread && !comments.markerProps(marker.thread)?.selected)) return null
        return <div key={`range-${marker.thread}`} className="sheet-comment-range" style={onCanvas(marker.range)} data-testid="sheet-comment-range" data-thread={marker.thread} />
      })}
      {comments && markers.map((marker) => {
        const at = markerTarget(view, pins, marker)
        const props = comments.markerProps(marker.thread)
        if (!props) return null
        // The frame's thread for this marker (`markers: 'kit'`): shown beside the thread's cells,
        // anchored to all of them, so that it covers none (a thread's own popover would sit beside
        // its corner, over the rest of its range).
        const { renderThread, onPress, ...marked } = props
        const area = areas.get(marker.thread)
        const beside =
          renderThread && area ? (
            <Popover
              key={`thread-${marker.thread}`}
              open={opened === marker.thread}
              onOpenChange={(open) => {
                if (!open) setOpened((was) => (was === marker.thread ? null : was))
              }}
            >
              <PopoverAnchor asChild>
                <div className="sheet-comment-area" style={onCanvas(area)} aria-hidden="true" />
              </PopoverAnchor>
              <PopoverContent
                className="kui-comment-popover"
                side="right"
                align="start"
                sideOffset={6}
                // A press on the thread's own marker toggles it (below), not a press outside.
                onInteractOutside={(event) => {
                  if (event.target instanceof Element && event.target.closest('.sheet-comment-marker')?.getAttribute('data-thread') === marker.thread) event.preventDefault()
                }}
                data-testid={props.testId ? `${props.testId}-popover` : undefined}
              >
                {opened === marker.thread ? renderThread(() => setOpened(null)) : null}
              </PopoverContent>
            </Popover>
          ) : null
        if (!at) return beside
        return (
          <Fragment key={marker.thread}>
            {beside}
            <div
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
              <CommentMarker
                {...marked}
                onPress={(event) => {
                  onPress?.(event)
                  if (renderThread) setOpened((was) => (was === marker.thread ? null : marker.thread))
                }}
                label={label(marker.count)}
              />
            </div>
          </Fragment>
        )
      })}
    </>
  )
}

/** A rectangle in document pixels. */
type Rect = { x: number; y: number; width: number; height: number }

/** A place's area (points) in document pixels, as the canvas draws the cells. */
function pixels(area: { x: number; y: number; width: number; height: number }): Rect {
  return { x: (area.x * 4) / 3, y: (area.y * 4) / 3, width: (area.width * 4) / 3, height: (area.height * 4) / 3 }
}
