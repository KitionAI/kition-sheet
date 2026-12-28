/**
 * Where comment threads are marked on the grid (KitCommon CM-C8, a cell's corner). Comments are the
 * workbook's own threads only, on every host (Q3): `comment.list`, each anchored on its cell by its
 * reference and found again after rows and columns move (`editor.commentPlaces`). A new thread is
 * on the selected cells, named by the engine's anchor (`editor.commentAnchor`). The kit does not
 * hand threads to a host that offers to keep them (it does not list `comment-anchors`).
 */
import type { KitCommentAnchor } from '@kition/base/protocol'

export type RunEngine = (command: string, params: Record<string, unknown>) => Promise<string>

/** A rectangle on the canvas, in points. */
export type Area = { x: number; y: number; width: number; height: number }

/** A run of a note's text as its box draws it (`editor.commentPlaces`, a note's `runs`). */
export type NoteRun = { text: string; bold?: boolean; italic?: boolean; underline?: boolean; strike?: boolean; color?: string; size?: number; font?: string }

/**
 * A note's box as the file gives it (`editor.commentPlaces`, `note`): its rectangle (`box`, in
 * points; absent: the default box beside the cell), its fill and border colours, its text's runs.
 */
export type NoteLook = { box?: Area; fill?: string; stroke?: string; runs?: NoteRun[] }

/**
 * What `editor.commentPlaces` answers for one anchor (its read-only `area` on the canvas, in
 * points; a thread about a range: its own `cell`'s area; a note's look).
 */
export type CommentPlace = { found: boolean; sheet?: string; range?: string; active?: boolean; area?: Area; cell?: Area; note?: NoteLook }

/** Document pixels in a point: a place's area is in points, the canvas draws pixels at 96 dpi. */
const PX_PER_PT = 4 / 3

/**
 * A thread's marker: the document point of its cell's top-right corner; a thread about a range
 * has the range too (`range`, document pixels), outlined while the thread is hovered or selected.
 */
export type CommentMarker = { thread: string; x: number; y: number; count: number; range?: { x: number; y: number; width: number; height: number } }

/** A thread as the markers need it (the workbook's own, `comment.list`). */
export type MarkedThread = { id: string; resolved: boolean; count: number }

/** A note's box beside its cell, in document pixels: 108 × 59.25 pt, a little right of the cell. */
export const NOTE_BOX = { dx: 15, dy: -2, width: 144, height: 79 }

/** A note box's place on the canvas, in CSS pixels; `placed`: where the file put it (else the default box). */
export type NoteRect = { left: number; top: number; width: number; height: number; placed: boolean }

/**
 * Where a note's box is on the canvas: the rectangle the file gives it (`box`, in points), which
 * moves and scales with the cells it covers, else the default box beside its cell's top-right
 * corner (`corner`, in document pixels).
 */
export function noteBoxRect(view: MarkerView, pins: Pins, corner: { x: number; y: number }, box?: Area): NoteRect {
  if (box && [box.x, box.y, box.width, box.height].every(Number.isFinite) && box.width > 0 && box.height > 0) {
    const at = toScreen(view, pins, box.x * PX_PER_PT, box.y * PX_PER_PT)
    return { left: at.x, top: at.y, width: box.width * PX_PER_PT * view.zoom, height: box.height * PX_PER_PT * view.zoom, placed: true }
  }
  const at = toScreen(view, pins, corner.x + NOTE_BOX.dx, corner.y + NOTE_BOX.dy)
  return { left: at.x, top: at.y, width: NOTE_BOX.width * view.zoom, height: NOTE_BOX.height * view.zoom, placed: false }
}

/** A colour the box may use: `#rrggbb` only (the engine's answer), else none. */
export function noteColor(color: unknown): string | undefined {
  return typeof color === 'string' && /^#[0-9a-f]{6}$/i.test(color) ? color : undefined
}

/** The CSS of one run of a note's text at `zoom` (a size in points; a face, quoted). */
export function noteRunStyle(run: NoteRun, zoom: number): Record<string, string> {
  const style: Record<string, string> = {}
  if (run.bold) style.fontWeight = 'bold'
  if (run.italic) style.fontStyle = 'italic'
  const lines = [run.underline ? 'underline' : '', run.strike ? 'line-through' : ''].filter(Boolean)
  if (lines.length) style.textDecoration = lines.join(' ')
  const color = noteColor(run.color)
  if (color) style.color = color
  if (typeof run.size === 'number' && Number.isFinite(run.size) && run.size > 0) style.fontSize = `${run.size * PX_PER_PT * zoom}px`
  if (typeof run.font === 'string' && run.font) style.fontFamily = `"${run.font.replace(/["\\]/g, '')}"`
  return style
}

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
 * are not marked unless the person shows them, CM-C8: a resolved thread while it is `selected`).
 */
export function commentMarkers(threads: readonly MarkedThread[], places: readonly CommentPlace[], selected: string | null = null): CommentMarker[] {
  const markers: CommentMarker[] = []
  threads.forEach((thread, index) => {
    const place = places[index]
    if ((thread.resolved && thread.id !== selected) || !place?.found || !place.active || !place.area) return
    // A thread about a range is marked on its own cell.
    const { x, y, width } = place.cell ?? place.area
    if (![x, y, width].every(Number.isFinite)) return
    const marker: CommentMarker = { thread: thread.id, x: (x + width) * PX_PER_PT, y: y * PX_PER_PT, count: thread.count }
    if (place.cell) {
      const range = place.area
      marker.range = { x: range.x * PX_PER_PT, y: range.y * PX_PER_PT, width: range.width * PX_PER_PT, height: range.height * PX_PER_PT }
    }
    markers.push(marker)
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
