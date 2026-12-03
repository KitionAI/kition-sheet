/**
 * What the person's view of the workbook is (viewState.ts, kit-data sheet.md Q9): the kept
 * value's shape, reading one back, what of it to restore, and the view to keep now. Plain
 * functions, apart from the hook that reads and writes them.
 */
export type Camera = { x: number; y: number; zoom: number }
export type SheetViewState = { v: 1; page?: string; camera?: Camera; active?: string }
/** A sheet of the workbook: its id (`page`) and its name, in tab order. */
export type SheetPage = { page: string; name: string }

/** How long the view rests before it is written, ms. */
export const VIEW_STATE_PAUSE_MS = 1000
/** The zoom a kept camera is kept within (the grid's 10% to 400%). */
export const MIN_ZOOM = 0.1
export const MAX_ZOOM = 4

const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value)
const CELL = /^\$?[A-Z]{1,3}\$?[1-9][0-9]{0,6}$/

/** A kept view state, or null for anything else (another version, a malformed one). */
export function parseViewState(state: unknown): SheetViewState | null {
  const value = state as { v?: unknown; page?: unknown; camera?: { x?: unknown; y?: unknown; zoom?: unknown }; active?: unknown } | null
  if (!value || typeof value !== 'object' || value.v !== 1) return null
  const out: SheetViewState = { v: 1 }
  if (typeof value.page === 'string' && value.page) out.page = value.page
  const camera = value.camera
  if (camera && finite(camera.x) && finite(camera.y) && finite(camera.zoom) && camera.zoom > 0) {
    out.camera = { x: Math.max(0, camera.x), y: Math.max(0, camera.y), zoom: Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, camera.zoom)) }
  }
  if (typeof value.active === 'string' && CELL.test(value.active.toUpperCase())) out.active = value.active.toUpperCase()
  return out
}

/**
 * What to restore of `kept` in a workbook with `pages`, whose sheet `shown` is shown: the sheet to
 * show (null: stay), and the camera and active cell, which belong to the kept sheet: a kept sheet
 * that is gone takes neither.
 */
export function restoreOf(kept: SheetViewState | null, pages: readonly SheetPage[], shown: string | null): { sheet: string | null; camera: Camera | null; active: string | null } {
  if (!kept) return { sheet: null, camera: null, active: null }
  const page = kept.page ? pages.find((item) => item.page === kept.page) : undefined
  if (kept.page && !page) return { sheet: null, camera: null, active: null }
  return { sheet: page && page.name !== shown ? page.name : null, camera: kept.camera ?? null, active: kept.active ?? null }
}

/** The view to keep now: the sheet `shown` among `pages`, the camera and the active cell. */
export function viewOf(pages: readonly SheetPage[], shown: string | null, camera: Camera | null, active: string | null): SheetViewState {
  const page = pages.find((item) => item.name === shown)?.page
  return {
    v: 1,
    ...(page ? { page } : {}),
    ...(camera ? { camera: { x: Math.max(0, camera.x), y: Math.max(0, camera.y), zoom: camera.zoom } } : {}),
    ...(active ? { active } : {}),
  }
}
