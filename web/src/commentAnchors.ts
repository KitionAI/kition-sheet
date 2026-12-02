/**
 * Where comment threads are marked on the grid (KitCommon CM-C8, a cell's corner): the workbook's
 * own threads (`comment.list`, anchored on their cell by its reference) and the threads a host
 * keeps itself (Kit UI protocol 2.6 section 7k, capability `comment-anchors`; Kition One), whose
 * anchors the engine names by the replica's objects (`editor.commentAnchor`) and finds again after
 * rows and columns move (`editor.commentPlaces`). A new comment on the selected cells goes to such
 * a host as `comment.create`; a press on its marker sends `comments/activated`.
 *
 * Coexistence with the workbook's own comments and notes: in such a host, New Comment goes to the
 * host; comments and notes already in the file stay in the file, and the Review tab's other
 * comment and note commands keep acting on them. Elsewhere New Comment writes into the file.
 */
import type { KitCommentAnchor } from '@kition/sdk/protocol'

export type RunEngine = (command: string, params: Record<string, unknown>) => Promise<string>

/** What `editor.commentPlaces` answers for one anchor. */
export type CommentPlace = { found: boolean; sheet?: string; range?: string; active?: boolean; rect?: [number, number, number, number] }

/** A thread's marker: the document point of its range's top-right corner. */
export type CommentMarker = { thread: string; x: number; y: number; count: number }

/** A thread as the markers need it: the host's (`comments/show`) or the workbook's own (`comment.list`). */
export type MarkedThread = { id: string; resolved: boolean; count: number }

/** The canvas view (`KitCanvasView`) and the document's pinned bands, as the canvas maps points. */
export type MarkerView = { x: number; y: number; zoom: number; width: number; height: number }
export type Pins = { left: number; top: number }

/** A marker's click target, in CSS pixels (Tessera's cell marker sits in its top-right corner). */
export const MARKER_TARGET = 16

/** The host's comment features this person has: marking the host's threads, and commenting. */
export function hostCommenting(host: { commentAnchors: boolean; hasService: (service: 'comment.create') => boolean }) {
  return { marks: host.commentAnchors, creates: host.commentAnchors && host.hasService('comment.create') }
}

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

/** Where each anchor is now (`found: false` for each when the engine answers nothing usable). */
export async function commentPlaces(run: RunEngine, anchors: readonly KitCommentAnchor[]): Promise<CommentPlace[]> {
  if (anchors.length === 0) return []
  const answer = parse(await run('editor.commentPlaces', { anchors: anchors.map((anchor) => ({ ids: anchor.ids })) })) as { places?: unknown } | null
  const places = Array.isArray(answer?.places) ? (answer.places as CommentPlace[]) : []
  return anchors.map((_, index) => places[index] ?? { found: false })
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
    if (thread.resolved || !place?.found || !place.active || !Array.isArray(place.rect)) return
    const [x, y, width] = place.rect
    if (![x, y, width].every(Number.isFinite)) return
    markers.push({ thread: thread.id, x: x + width, y, count: thread.count })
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

/** Why a host refused a service (`error.data.reason`), if it says. */
export function refusalReason(error: unknown): string | null {
  const data = (error as { data?: { reason?: unknown } } | null)?.data
  return typeof data?.reason === 'string' ? data.reason : null
}
