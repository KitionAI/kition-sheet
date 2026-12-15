/**
 * Where comment threads are marked on the grid (KitCommon CM-C8, a cell's corner). Comments are the
 * workbook's own threads only, on every host (Q3): `comment.list`, each anchored on its cell by its
 * reference and found again after rows and columns move (`editor.commentPlaces`). A new thread is
 * on the selected cells, named by the engine's anchor (`editor.commentAnchor`). The kit does not
 * hand threads to a host that offers to keep them (it does not list `comment-anchors`).
 */
import type { KitCommentAnchor } from '@kition/sdk/protocol'

export type RunEngine = (command: string, params: Record<string, unknown>) => Promise<string>

/** What `editor.commentPlaces` answers for one anchor (its read-only `area` on the canvas, in points). */
export type CommentPlace = { found: boolean; sheet?: string; range?: string; active?: boolean; area?: { x: number; y: number; width: number; height: number } }

/** Document pixels in a point: a place's area is in points, the canvas draws pixels at 96 dpi. */
const PX_PER_PT = 4 / 3

/** A thread's marker: the document point of its range's top-right corner. */
export type CommentMarker = { thread: string; x: number; y: number; count: number }

/** A thread as the markers need it (the workbook's own, `comment.list`). */
export type MarkedThread = { id: string; resolved: boolean; count: number }

/** A note's box beside its cell, in document pixels: 108 × 59.25 pt, a little right of the cell. */
export const NOTE_BOX = { dx: 15, dy: -2, width: 144, height: 79 }

/** Whether a note shows on the grid: shown by itself, all notes shown, or its cell hovered. */
export function noteShows(note: { shown?: boolean }, allShown: boolean, hovered: boolean): boolean {
  return note.shown === true || allShown || hovered
}

/** The canvas view (`KitCanvasView`) and the document's pinned bands, as the canvas maps points. */
export type MarkerView = { x: number; y: number; zoom: number; width: number; height: number }
export type Pins = { left: number; top: number }

/** A marker's click target, in CSS pixels (Tessera's cell marker sits in its top-right corner). */
export const MARKER_TARGET = 16

function parse(text: string): unknown {
  try {
    return JSON.parse(text)
  } catch {
    return null
  }
}

/** The selection's anchor, from the engine. */
export async function selectionAnchor(run: RunEngine): Promise<KitCommentAnchor> {
  const answer = parse(await run('editor.commentAnchor', {})) as { anchor?: KitCommentAnchor } | null
  if (!answer?.anchor || !Array.isArray(answer.anchor.ids) || answer.anchor.ids.length === 0) throw new Error('the selection has no anchor')
  return answer.anchor
}

/**
 * Where the workbook's own threads are now: each anchored on its cell by its reference (`label`,
 * `Sheet1!B4`, and `page` its sheet), which `editor.commentPlaces` finds without ids.
 */
export async function ownPlaces(run: RunEngine, anchors: readonly KitCommentAnchor[]): Promise<CommentPlace[]> {
  if (anchors.length === 0) return []
  const named = anchors.map((anchor) => ({ ...(anchor.label ? { label: anchor.label } : {}), ...(anchor.page !== undefined ? { page: anchor.page } : {}) }))
  const answer = parse(await run('editor.commentPlaces', { anchors: named })) as { places?: unknown } | null
  const places = Array.isArray(answer?.places) ? (answer.places as CommentPlace[]) : []
  return anchors.map((_, index) => places[index] ?? { found: false })
}

/**
 * The markers to draw: one per open thread whose anchor is on the active sheet (resolved threads
 * are not marked unless the person shows them, CM-C8).
 */
export function commentMarkers(threads: readonly MarkedThread[], places: readonly CommentPlace[]): CommentMarker[] {
  const markers: CommentMarker[] = []
  threads.forEach((thread, index) => {
    const place = places[index]
    if (thread.resolved || !place?.found || !place.active || !place.area) return
    const { x, y, width } = place.area
    if (![x, y, width].every(Number.isFinite)) return
    markers.push({ thread: thread.id, x: (x + width) * PX_PER_PT, y: y * PX_PER_PT, count: thread.count })
  })
  return markers
}

/** Where a document point is on the canvas, in CSS pixels (the canvas's own `toScreen`). */
export function toScreen(view: MarkerView, pins: Pins, x: number, y: number) {
  return { x: (x < pins.left ? x : x - view.x) * view.zoom, y: (y < pins.top ? y : y - view.y) * view.zoom }
}

/**
 * A marker's click target on the canvas (its top-left corner, CSS pixels), or `null` when the
 * corner is out of view or scrolled under a pinned band (frozen panes, the headings).
 */
export function markerTarget(view: MarkerView, pins: Pins, marker: CommentMarker) {
  const at = toScreen(view, pins, marker.x, marker.y)
  const underLeft = marker.x >= pins.left && at.x < pins.left * view.zoom
  const underTop = marker.y >= pins.top && at.y < pins.top * view.zoom
  if (underLeft || underTop || at.x <= 0 || at.y < 0 || at.x > view.width || at.y >= view.height) return null
  return { left: at.x - MARKER_TARGET, top: at.y }
}
