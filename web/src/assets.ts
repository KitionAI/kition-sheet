/**
 * Pictures and kept parts as host assets (kit-assets standard, kit-data sheet.md Q6): the
 * workbook's KDM state holds `kition-asset:<sha256>` references and never their bytes, and nothing
 * sends bytes with a change. The engine keeps the bytes it has (a file's own pictures, a picture
 * just inserted); this editor puts those into the host's asset store, and fetches from it the ones
 * a collaborator's change or a stored KDM state references that the engine lacks (`assets`,
 * `assetBytes`, `addAsset` of the engine).
 */
import { useEffect, useLayoutEffect, useMemo, type RefObject } from 'react'
import { assetHashOf, assetRef, getAsset, hostKeepsAssets, putAsset, type HostConnection, type KitSession } from '@kition/sdk/editor'
import { WorkbookAssets } from './assetStore'
import type { SheetInfo } from './sheet'

type Session = KitSession<SheetInfo>
type Translate = (key: string, params?: Record<string, string | number>) => string

/** Commands that add a picture's bytes to the workbook. */
const ADDS_PICTURE = new Set(['image.insert'])
/** Commands whose file carries the workbook's pictures: they wait for the ones on their way. */
const CARRIES_PICTURES = new Set(['file.export', 'file.saveCopy', 'file.print'])

/**
 * Puts the engine's assets into the host's store and fetches the ones it lacks, after each change.
 * `assets` is the open workbook's, for a file about to be written.
 */
export function useSheetAssets(host: HostConnection, session: Session, assets: RefObject<WorkbookAssets | null>) {
  const { doc, change, run } = session
  const content = `${doc?.info.dirty}|${doc?.info.kdmState?.join(',') ?? 'none'}`
  useLayoutEffect(() => {
    assets.current = doc
      ? new WorkbookAssets(doc, {
          put: async (bytes, mime) => assetHashOf((await putAsset(host, bytes, mime)) ?? ''),
          get: async (hash) => (await getAsset(host, assetRef(hash)))?.bytes ?? null,
        })
      : null
  }, [host, doc, assets])
  useEffect(() => {
    const of = assets.current
    if (!of) return
    let current = true
    void (async () => {
      if (hostKeepsAssets(host) && !host.readOnly) await of.store()
      // The pictures that were empty show now: the canvas draws them again.
      if ((await of.fetch()) && current) void run('file.inspect', {}, null, { refresh: 'repaint' })
    })().catch((error) => console.warn('[sheet] assets', error))
    return () => {
      current = false
    }
  // After each change of the document's content (its KDM state's version: an edit, a peer's batch),
  // not each selection move, which moves the revision but writes nothing.
  }, [host, doc, content, run, assets])
}

/**
 * A host that keeps no assets cannot take a picture: inserting one is refused and said (K4). A file
 * that carries the workbook's pictures is asked for once those on their way are here.
 */
export function useAssetGuard(host: HostConnection, session: Session, t: Translate, assets: RefObject<WorkbookAssets | null>): Session {
  const keeps = hostKeepsAssets(host)
  const { run } = session
  const guarded = useMemo<Session['run']>(
    () => (command, params = {}, ...rest) => {
      if (!keeps && ADDS_PICTURE.has(command)) {
        host.notify({ level: 'warning', title: t('assetsUnavailable') })
        return Promise.resolve(null)
      }
      const ready = CARRIES_PICTURES.has(command) ? assets.current?.fetch() : undefined
      // The engine says how many are missing when some could not be had.
      return ready ? ready.catch(() => false).then(() => run(command, params, ...rest)) : run(command, params, ...rest)
    },
    [keeps, host, run, t, assets],
  )
  return useMemo(() => ({ ...session, run: guarded }), [session, guarded])
}
