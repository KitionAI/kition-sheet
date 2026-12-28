import { useEffect, useMemo, useState, useSyncExternalStore } from 'react'
import { CollaborationOverlay, useHistoryAuthors, useKitEditor, useLeases, usePresence, type CollaborationLocate, type KitEngine, type KitPresence, type PresenceRect } from '@kition/base/editor'
import type { ViewStore } from './CommentMarks'

type Rect = [number, number, number, number]
type Target = Parameters<CollaborationLocate>[0]

/** Clip each axis against the frozen and scrolling parts of the canvas separately. */
function intervals(start: number, length: number, pin: number, scroll: number, extent: number) {
  const ranges: [number, number][] = []
  const end = start + length
  const pinnedStart = Math.max(0, start)
  const pinnedEnd = Math.min(pin, end, extent)
  if (pinnedStart < pinnedEnd) ranges.push([pinnedStart, pinnedEnd])
  const a = Math.max(pin, start - scroll)
  const b = Math.min(extent, end - scroll)
  if (a < b) ranges.push([a, b])
  return ranges
}

export function SheetCollaboration({ doc, views, revision }: { doc: KitEngine; views: ViewStore; revision: number }) {
  const { host } = useKitEditor()
  const view = useSyncExternalStore(views.subscribe, views.get)
  const [local, setLocal] = useState<KitPresence>({ selection: [] })
  const [offsets, setOffsets] = useState<[number, number] | null>(null)
  useEffect(() => {
    if (!host.readOnly) return
    const read = () => {
      const field = document.activeElement
      if (!(field instanceof HTMLTextAreaElement) || !field.classList.contains('sheet-formula')) {
        setOffsets(null)
        return
      }
      const scalar = (index: number) => Array.from(field.value.slice(0, index)).length
      const start = scalar(field.selectionStart)
      const end = scalar(field.selectionEnd)
      setOffsets(field.selectionDirection === 'backward' ? [end, start] : [start, end])
    }
    for (const event of ['select', 'focusin', 'focusout', 'selectionchange']) document.addEventListener(event, read, true)
    return () => {
      for (const event of ['select', 'focusin', 'focusout', 'selectionchange']) document.removeEventListener(event, read, true)
    }
  }, [host.readOnly])
  const shared = { ...local, ...(view && { viewport: { x: view.x, y: view.y, zoom: view.zoom } }) }
  if (offsets && local.selection.length === 1) {
    const position = (offset: number) => ({ object: local.selection[0]!, field: 'text', offset })
    shared.caret = position(offsets[1])
    if (offsets[0] !== offsets[1]) shared.textRange = { anchor: position(offsets[0]), focus: shared.caret }
  }
  const { peers, available } = usePresence(host, shared)
  const { leases } = useLeases()
  const authors = useHistoryAuthors(host.historyAuthors)
  useEffect(() => {
    if (!available) return
    let current = true
    void doc.invoke<string>('collaborationPresence').then(raw => {
      if (current) setLocal(JSON.parse(raw) as KitPresence)
    }).catch(() => undefined)
    return () => { current = false }
  }, [available, doc, revision])

  const targets: Target[] = []
  for (const peer of peers) {
    targets.push(...peer.selection)
    if (peer.caret) targets.push(peer.caret)
    if (peer.textRange) targets.push(peer.textRange, peer.textRange.focus)
  }
  targets.push(...leases.filter(l => !l.holder.self).map(l => l.scope))
  for (const author of authors) targets.push(...author.objects)
  const keys = JSON.stringify([...new Set(targets.map(t => JSON.stringify(t)))])
  const [places, setPlaces] = useState(new Map<string, Rect[]>())
  useEffect(() => {
    let current = true
    const names: string[] = JSON.parse(keys)
    if (!names.length) return
    void doc.invoke<string>('collaborationPlaces', JSON.stringify(names.map(n => JSON.parse(n)))).then(raw => {
      const result: (Rect[] | null)[] = JSON.parse(raw)
      if (current) setPlaces(new Map(names.map((name, i) => [name, result[i] ?? []])))
    }).catch(() => { if (current) setPlaces(new Map()) })
    return () => { current = false }
  }, [keys, revision, doc])
  const locate = useMemo<CollaborationLocate>(() => target => {
    if (!view) return null
    const rects: PresenceRect[] = []
    const { x, y, zoom, width, height } = view
    for (const [left, top, w, h] of places.get(JSON.stringify(target)) ?? []) {
      for (const [a, b] of intervals(left, w, doc.pinned?.left ?? 0, x, width / zoom)) {
        for (const [c, d] of intervals(top, h, doc.pinned?.top ?? 0, y, height / zoom)) {
          rects.push({ x: a * zoom, y: c * zoom, width: (b - a) * zoom, height: (d - c) * zoom })
        }
      }
    }
    return rects
  }, [doc, places, view])
  return <CollaborationOverlay locate={locate} />
}
