/**
 * The person's view of the workbook (Kit UI protocol section 7n, capability `view-state`,
 * kit-data sheet.md Q9): the sheet shown (`page`, the sheet's id), where the grid is scrolled to
 * and its zoom (`camera`: `x`, `y`, the view's top-left corner in document points; `zoom`), and
 * the active cell (`active`). Kept by the host per person and device, never in a `.ksheet` or the
 * KDM state. Read when the workbook opens, before the grid draws: this person's view wins over the
 * one an `.xlsx` carries (which the engine restored as it opened the file); a remembered sheet that
 * is gone leaves the sheet the file opens on, and its camera and cell go with it. Written a second
 * after the view stops changing, when the sheet shown changes, when the page goes away and after
 * each save (`useKitSession`'s `viewState`). A read-only person's view is kept too; a write the
 * host refuses changes nothing else.
 *
 * The SDK has no shared view-state hook yet: this follows the board kit's
 * (`kition-board/web/src/board/viewState.ts`), with its two halves (read the view now, restore a
 * kept one) apart, so it can move into one.
 */
import { useCallback, useEffect, useRef, useState } from 'react'
import { readViewState, writeViewState, type HostConnection, type KitViewState } from '@kition/base/editor'
import { VIEW_STATE_PAUSE_MS, parseViewState, restoreOf, viewOf, type Camera, type SheetPage } from './viewStateRules'

export { MAX_ZOOM, MIN_ZOOM, VIEW_STATE_PAUSE_MS, parseViewState, restoreOf, viewOf } from './viewStateRules'
export type { Camera, SheetPage, SheetViewState } from './viewStateRules'

type Options = {
  host: HostConnection
  /** The open engine (a new one is a new document). */
  doc: unknown
  /** The workbook's sheets, once known (the engine's `pages`). */
  pages: readonly SheetPage[] | null
  /** The sheet shown and its active cell, from the engine's `inspect()`. */
  sheet: string | null
  active: string | null
  /** Shows a sheet and selects a cell (view state, no edit). */
  activate: (sheet: string) => Promise<unknown>
  select: (cell: string) => Promise<unknown>
  /** The grid's camera now, or null before it is laid out. */
  camera: () => Camera | null
}

export type SheetViewStateKeeper = {
  /** The kept view was read (and its sheet and cell shown): the grid may draw. */
  ready: boolean
  /** The camera to open with, once ready; null for the grid's own (the top-left cell, 1:1). */
  camera: Camera | null
  /** The sheet that camera is on (the kept sheet, shown as the workbook opened). */
  cameraSheet: string | null
  /** The grid's view moved: written once it rests. */
  moved: () => void
  /** The view as kept now, for `useKitSession`'s `viewState` (undefined until ready). */
  current: () => KitViewState | undefined
}

/** Reads the kept view as a workbook opens and keeps the person's view as it changes. */
export function useSheetViewState({ host, doc, pages, sheet, active, activate, select, camera }: Options): SheetViewStateKeeper {
  const path = host.init.document.path
  // A host that keeps no view state (no capability `view-state`) has nothing to read: the grid
  // draws at once, as the file opened it.
  const keeps = host.files.viewState !== undefined
  const [restored, setRestored] = useState<{ doc: unknown; camera: Camera | null; sheet: string | null } | null>(null)
  const reading = useRef<unknown>(null)
  const latest = useRef({ pages, sheet, active, camera, activate, select })
  latest.current = { pages, sheet, active, camera, activate, select }
  const ready = !keeps || (restored !== null && restored.doc === doc)
  const readyRef = useRef(ready)
  readyRef.current = ready

  // Read once per opened document, before the grid draws.
  const known = pages !== null && sheet !== null
  useEffect(() => {
    if (!keeps || !doc || !known || reading.current === doc) return
    reading.current = doc
    let current = true
    void (async () => {
      const kept = parseViewState((await readViewState(host.files, path).catch(() => null))?.state ?? null)
      const now = latest.current
      const restore = restoreOf(kept, now.pages ?? [], now.sheet)
      if (restore.sheet) await now.activate(restore.sheet).catch(() => undefined)
      if (restore.active) await now.select(restore.active).catch(() => undefined)
      if (current) setRestored({ doc, camera: restore.camera, sheet: restore.sheet ?? now.sheet })
    })()
    return () => {
      current = false
      if (reading.current === doc) reading.current = null
    }
  }, [doc, host, keeps, known, path])

  // Until the grid reports its view, the camera it opens with is the one restored.
  const restoredCamera = useRef<Camera | null>(null)
  restoredCamera.current = restored !== null && restored.doc === doc ? restored.camera : null
  const current = useCallback((): KitViewState | undefined => {
    if (!readyRef.current) return undefined
    const now = latest.current
    return { state: viewOf(now.pages ?? [], now.sheet, now.camera() ?? restoredCamera.current, now.active) }
  }, [])

  const written = useRef<string | null>(null)
  const write = useCallback(() => {
    const value = keeps ? current() : undefined
    if (!value) return
    const text = JSON.stringify(value.state)
    if (text === written.current) return
    written.current = text
    void writeViewState(host.files, path, value).catch(() => undefined)
  }, [current, host, keeps, path])

  const timer = useRef<number | null>(null)
  const moved = useCallback(() => {
    if (!keeps || !readyRef.current) return
    if (timer.current !== null) window.clearTimeout(timer.current)
    timer.current = window.setTimeout(() => {
      timer.current = null
      write()
    }, VIEW_STATE_PAUSE_MS)
  }, [keeps, write])

  // Another sheet shown: written at once. Another active cell: once the view rests.
  useEffect(() => {
    if (ready) write()
  }, [sheet, ready, write])
  useEffect(() => {
    if (ready) moved()
  }, [active, ready, moved])

  // The page going away (closed, reloaded, hidden): written at once.
  useEffect(() => {
    const away = () => {
      if (timer.current !== null) window.clearTimeout(timer.current)
      timer.current = null
      write()
    }
    const hidden = () => {
      if (document.visibilityState === 'hidden') away()
    }
    window.addEventListener('pagehide', away)
    document.addEventListener('visibilitychange', hidden)
    return () => {
      window.removeEventListener('pagehide', away)
      document.removeEventListener('visibilitychange', hidden)
      away()
    }
  }, [write])

  const mine = ready && restored !== null && restored.doc === doc
  return { ready, camera: mine ? restored.camera : null, cameraSheet: mine ? restored.sheet : null, moved, current }
}
