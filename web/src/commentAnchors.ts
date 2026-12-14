/** Workbook threads follow the file's cells. Host threads address a worksheet and an A1 range. */
import type { HostConnection } from '@kition/sdk/editor'
import type { KitCommentAnchor } from '@kition/sdk/protocol'

/** An anchor service alone does not change ownership of workbook comments. */
export function hostOwnsComments(host: HostConnection) {
  return 'hostComments' in host && host.hostComments === true
}

export type RunEngine = (command: string, params: Record<string, unknown>) => Promise<string>

/** What `editor.commentPlaces` answers for one anchor (its read-only `area` on the canvas, in points). */
export type CommentPlace = { found: boolean; visible?: boolean; sheet?: string; sheetId?: string; range?: string; active?: boolean; area?: { x: number; y: number; width: number; height: number } }

/** Document pixels in a point: a place's area is in points, the canvas draws pixels at 96 dpi. */
const PX_PER_PT = 4 / 3
// bindings/wasm/src/comments.rs limits each engine request, not a host list.
const PLACES_LIMIT = 1000
type Address = KitCommentAnchor & { sheetId?: string }

/** A thread's marker: the document point of its range's top-right corner. */
type ThreadSource = 'file' | 'host'
export type CommentMarker = { source: ThreadSource; id: string; x: number; y: number; count: number }

/** Thread ids are unique only within their source. */
export type MarkedThread = { source: ThreadSource; id: string; resolved: boolean; count: number }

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

/** A host can reopen the file without a replica. Keep the sheet name and a cell address,
 * including on blank cells. A disjoint selection anchors to its active cell. */
export function hostAnchor({ sheet, sheetId, selection, active, shapes }: { sheet: string; sheetId: string; selection: string; active: string; shapes: readonly string[] }): KitCommentAnchor | null {
  if (!sheet || !sheetId || !selection || shapes.length) return null
  const range = selection.includes(',') ? active : selection
  const name = /^[a-z_][a-z0-9_.]*$/i.test(sheet) ? sheet : `'${sheet.replaceAll("'", "''")}'`
  return { ids: [sheetId], page: sheet, label: `${name}!${range}` }
}

/** Pass the engine the name and range separately. An incomplete or contradictory address must
 * never resolve against the current sheet just because it happens to be active. */
export function hostReference({ ids, page, label, field, point, range }: KitCommentAnchor): Address {
  if (!page || !label || field || point || range) return {}
  if (ids && (ids.length !== 1 || !/^sheet:[1-9]\d*$/.test(ids[0]))) return {}
  const split = label.lastIndexOf('!')
  const name = label.slice(0, split)
  if (split >= 0 && name !== page && name !== `'${page.replaceAll("'", "''")}'`) return {}
  return { page, label: label.slice(split + 1), ...(ids && { sheetId: ids[0] }) }
}

/** Keep the native sheetId separate from the engine's replica ids. Preserve each batch's
 * indexes even when the engine returns a short or malformed answer. */
export async function ownPlaces(run: RunEngine, anchors: readonly Address[]): Promise<CommentPlace[]> {
  const result: CommentPlace[] = []
  for (let start = 0; start < anchors.length; start += PLACES_LIMIT) {
    const batch = anchors.slice(start, start + PLACES_LIMIT).map(({ label, page, sheetId }) => ({
      ...(label && { label }), ...(page !== undefined && { page }), ...(sheetId && { sheetId }),
    }))
    const answer = parse(await run('editor.commentPlaces', { anchors: batch })) as { places?: unknown } | null
    const places = Array.isArray(answer?.places) ? (answer.places as CommentPlace[]) : []
    for (let index = 0; index < batch.length; index++) result.push(places[index] ?? { found: false })
  }
  return result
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
    const { x, y, width, height } = place.area
    if (![x, y, width, height].every(Number.isFinite) || width <= 0 || height <= 0) return
    markers.push({ source: thread.source, id: thread.id, x: (x + width) * PX_PER_PT, y: y * PX_PER_PT, count: thread.count })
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
