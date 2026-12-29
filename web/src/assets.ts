/**
 * Pictures and kept parts as host assets (kit-assets standard, kit-data sheet.md Q6): the
 * workbook's KDM state holds `kition-asset:<sha256>` references and never their bytes, and nothing
 * sends bytes with a change. The engine keeps the bytes it has (a file's own pictures, a picture
 * just inserted); this editor puts those into the host's asset store, and fetches from it the ones
 * a collaborator's change or a stored KDM state references that the engine lacks (`assets`,
 * `assetBytes`, `addAsset` of the engine).
 */
import { useEffect, useLayoutEffect, useMemo, useRef, type RefObject } from 'react'
import { assetHashOf, assetRef, getAsset, hostKeepsAssets, putAsset, type HostConnection, type KitSession } from '@kition/base/editor'
import { WorkbookAssets } from './assetStore'
import type { SheetInfo } from './sheet'

type Session = KitSession<SheetInfo>
type Translate = (key: string, params?: Record<string, string | number>) => string

/** Commands that add a picture's bytes to the workbook. */
const ADDS_PICTURE = new Set(['image.insert'])
/** Commands whose file carries the workbook's pictures: they wait for the ones on their way. */
const CARRIES_PICTURES = new Set(['file.export', 'file.saveBytes', 'file.saveCopy', 'file.print'])

/**
 * Puts the engine's assets into the host's store and fetches the ones it lacks, after each change.
 * `assets` is the open workbook's, for a file about to be written.
 */
export function useSheetAssets(host: HostConnection, session: Session, t: Translate, assets: RefObject<WorkbookAssets | null>) {
  const { doc, run } = session
  const content = `${doc?.info.dirty}|${doc?.info.kdmState?.join(',') ?? 'none'}`
  const now = useRef({ run, t })
  now.current = { run, t }
  useLayoutEffect(() => {
    if (!doc) return void (assets.current = null)
    const of = new WorkbookAssets(
      doc,
      {
        put: async (bytes, mime) => assetHashOf((await putAsset(host, bytes, mime)) ?? ''),
        get: async (hash) => (await getAsset(host, assetRef(hash)))?.bytes ?? null,
      },
      {
        // The pictures that were empty show now: the canvas draws them again.
        shown: () => {
          if (assets.current === of) void now.current.run('file.inspect', {}, null, { refresh: 'repaint' })
        },
        lacking: (what, count) => host.notify({ level: 'warning', title: now.current.t(what === 'unstored' ? 'fileUnstoredPictures' : 'fileMissingPictures', { count }) }),
      },
    )
    assets.current = of
  }, [host, doc, assets])
  useEffect(() => {
    void assets.current?.follow(hostKeepsAssets(host) && !host.readOnly).catch((error) => console.warn('[sheet] assets', error))
  // After each change of the document's content (its KDM state's version: an edit, a peer's batch),
  // not each selection move, which moves the revision but writes nothing.
  }, [host, doc, content, assets])
}

/** How many pictures of another workbook a paste, whose answer this is, went without. */
export function picturesLeftOut(answer: string | null): number {
  if (!answer) return 0
  const { picturesLeftOut: count } = JSON.parse(answer) as { picturesLeftOut?: number }
  return count ?? 0
}

/**
 * A host that keeps no assets cannot take a picture: inserting one is refused and said (K4), and so are
 * those of a paste from another workbook, whose other cells come (`setKeepsAssets`, engine.ts). A file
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
      if (command === 'edit.paste') {
        return run(command, params, ...rest).then((answer) => {
          const count = picturesLeftOut(answer)
          if (count) host.notify({ level: 'warning', title: keeps ? t('picturesTooLarge', { count }) : t('assetsUnavailable') })
          return answer
        })
      }
      const ready = CARRIES_PICTURES.has(command) ? assets.current?.fetch() : undefined
      // The engine says how many are missing when some could not be had.
      return ready ? ready.catch(() => false).then(() => run(command, params, ...rest)) : run(command, params, ...rest)
    },
    [keeps, host, run, t, assets],
  )
  return useMemo(() => ({ ...session, run: guarded }), [session, guarded])
}
