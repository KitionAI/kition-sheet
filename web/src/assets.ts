/**
 * Pictures and kept parts as host assets (kit-assets standard, kit-data sheet.md Q6): the
 * workbook's KDM state holds `kition-asset:<sha256>` references and never their bytes, and nothing
 * sends bytes with a change. The engine keeps the bytes it has (a file's own pictures, a picture
 * just inserted); this editor puts those into the host's asset store, and fetches from it the ones
 * a collaborator's change or a stored KDM state references that the engine lacks (`assets`,
 * `assetBytes`, `addAsset` of the engine).
 */
import { useEffect, useMemo, useRef } from 'react'
import { assetRef, getAsset, hostKeepsAssets, putAsset, type HostConnection, type KitSession } from '@kition/sdk/editor'
import type { SheetInfo } from './sheet'

type Session = KitSession<SheetInfo>
type Asset = { hash: string; mime: string; have: boolean }
type Translate = (key: string, params?: Record<string, string | number>) => string

/** Commands that add a picture's bytes to the workbook. */
const ADDS_PICTURE = new Set(['image.insert'])

/** Puts the engine's assets into the host's store and fetches the ones it lacks, after each change. */
export function useSheetAssets(host: HostConnection, session: Session) {
  const put = useRef(new Set<string>())
  const asked = useRef(new Set<string>())
  const { doc, change, run } = session
  const content = `${doc?.info.dirty}|${doc?.info.kdmState?.join(',') ?? 'none'}`
  useEffect(() => {
    if (!doc || !hostKeepsAssets(host)) return
    let current = true
    void (async () => {
      let filled = false
      const list = JSON.parse(await doc.invoke<string>('assets')) as Asset[]
      for (const asset of list) {
        const ref = assetRef(asset.hash)
        if (asset.have && !host.readOnly && !put.current.has(asset.hash)) {
          put.current.add(asset.hash)
          const bytes = await doc.invoke<Uint8Array>('assetBytes', asset.hash)
          const stored = await putAsset(host, bytes, asset.mime).catch(() => null)
          if (stored !== ref) put.current.delete(asset.hash)
        } else if (!asset.have && !asked.current.has(asset.hash)) {
          asked.current.add(asset.hash)
          const found = await getAsset(host, ref)
          if (found) filled = (await doc.invoke<boolean>('addAsset', asset.hash, new Uint8Array(found.bytes))) || filled
          else asked.current.delete(asset.hash)
        }
      }
      // The pictures that were empty show now: the canvas draws them again.
      if (filled && current) void run('file.inspect', {}, null, { refresh: 'repaint' })
    })().catch((error) => console.warn('[sheet] assets', error))
    return () => {
      current = false
    }
  // After each change of the document's content (its KDM state's version: an edit, a peer's batch),
  // not each selection move, which moves the revision but writes nothing.
  }, [host, doc, content, run])
}

/** A host that keeps no assets cannot take a picture: inserting one is refused and said (K4). */
export function useAssetGuard(host: HostConnection, session: Session, t: Translate): Session {
  const keeps = hostKeepsAssets(host)
  const { run } = session
  const guarded = useMemo<Session['run'] | null>(() => {
    if (keeps) return null
    return (command, params = {}, ...rest) => {
      if (ADDS_PICTURE.has(command)) {
        host.notify({ level: 'warning', title: t('assetsUnavailable') })
        return Promise.resolve(null)
      }
      return run(command, params, ...rest)
    }
  }, [keeps, host, run, t])
  return guarded ? { ...session, run: guarded } : session
}
