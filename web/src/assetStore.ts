/**
 * A workbook's assets (its pictures and the parts it keeps as its file had them) between the engine
 * and the host's store. The workbook's KDM state, and so a `.ksheet`, names them by hash and holds
 * no bytes: a file that names an asset the store does not have shows an empty picture when it is
 * opened again. So the store has an asset before such a file is written, and the engine has it
 * before a file that carries its own pictures is. The workbook's own file is written even so
 * ({@link WorkbookAssets.writeOwn}): what a person did in the cells never waits for a picture.
 */

/** What is asked of the engine. */
export type AssetEngine = { invoke<T>(method: string, ...args: unknown[]): Promise<T>; save(): Promise<Uint8Array> }

/** The host's store: `null` from `put` and `get` when it did not take or does not have the asset. */
export type AssetHost = {
  put: (bytes: Uint8Array, mime: string) => Promise<string | null>
  get: (hash: string) => Promise<ArrayBuffer | null>
}

/** What the workbook's editor hears. */
export type AssetEvents = {
  /** Pictures that were empty show now. */
  shown: () => void
  /** The workbook's own file was written and lacks `count` of them: `missing`, not here; `unstored`, named by a `.ksheet` and not in the store. */
  lacking: (what: 'missing' | 'unstored', count: number) => void
}

type Asset = { hash: string; mime: string; have: boolean }

/** Longest a file waits for the assets on their way (ms), and once for each: a later file does not wait for that one again. */
export const WAIT_MS = 20_000

/** Files without pictures of their own. */
const TEXT = /\.(csv|tsv|tab|txt|html?)$/i

/** Both ways for one open workbook; an asset on its way is not sent or asked for twice. */
export class WorkbookAssets {
  private readonly put = new Map<string, Promise<boolean>>()
  private readonly asked = new Map<string, Promise<boolean>>()
  /** The assets a file waited for as long as it could: their way goes on, and no file waits again. */
  private readonly late = new Set<string>()
  /** The assets the person was told the workbook's file lacks. */
  private readonly told = new Set<string>()
  /** Whether a picture came since they were last drawn. */
  private came = false
  private readonly doc: AssetEngine
  private readonly host: AssetHost
  private readonly events: AssetEvents
  private readonly wait: number

  constructor(doc: AssetEngine, host: AssetHost, events: AssetEvents, wait = WAIT_MS) {
    this.doc = doc
    this.host = host
    this.events = events
    this.wait = wait
  }

  private async list(have: boolean): Promise<Asset[]> {
    return (JSON.parse(await this.doc.invoke<string>('assets')) as Asset[]).filter((asset) => asset.have === have)
  }

  /** Puts the assets the workbook has into the store; answers the ones it does not have (yet). */
  async store(): Promise<string[]> {
    return this.within(await this.list(true), (asset) => this.storeOne(asset))
  }

  /** Gets the assets the workbook lacks from the store; answers the ones it still lacks. */
  async fetch(): Promise<string[]> {
    const lacks = await this.list(false)
    if (!lacks.length) return []
    await this.within(lacks, (asset) => this.fetchOne(asset))
    return (await this.list(false)).map(({ hash }) => hash)
  }

  /** After a change: both ways, however long they take; `stores` when the store takes any. */
  async follow(stores: boolean): Promise<void> {
    if (stores) await Promise.allSettled((await this.list(true)).map((asset) => this.storeOne(asset)))
    await Promise.allSettled((await this.list(false)).map((asset) => this.fetchOne(asset)))
  }

  /**
   * Before a copy that only names the workbook's assets is written: throws, with how many, when the
   * store did not take them all, so no such file is.
   */
  async keep(): Promise<void> {
    const refused = (await this.store()).length
    if (refused) throw new Error(`${refused} of this workbook's pictures and kept parts could not be stored, so no Kition Sheet file was written: it names them and does not hold them.`)
  }

  /**
   * Writes the workbook's own file at `path`, whatever it lacks. The assets on their way are waited
   * for first; `bytes`, taken before that, are taken again when some came. What the file still lacks
   * is said, once for each asset, and the next save tries again.
   */
  async writeOwn<T>(path: string, bytes: Uint8Array, write: (bytes: Uint8Array) => Promise<T>): Promise<T> {
    if (TEXT.test(path)) return write(bytes)
    const names = /\.ksheet$/i.test(path)
    let lacks: string[] = []
    let whole = bytes
    try {
      if (names) lacks = await this.store()
      else {
        const before = (await this.list(false)).length
        lacks = before ? await this.fetch() : []
        if (lacks.length < before) whole = await this.doc.save()
      }
    } catch (error) {
      console.warn('[sheet] assets', error)
    }
    const written = await write(whole)
    if (lacks.some((hash) => !this.told.has(hash))) {
      lacks.forEach((hash) => this.told.add(hash))
      this.events.lacking(names ? 'unstored' : 'missing', lacks.length)
    }
    return written
  }

  /** The `assets` for which `work` came to nothing or is still under way after the wait. */
  private async within(assets: Asset[], work: (asset: Asset) => Promise<boolean>): Promise<string[]> {
    const open = new Set(assets.map(({ hash }) => hash))
    const undone = new Set(open)
    const works = assets.map(async (asset) => {
      const waits = !this.late.has(asset.hash)
      const settled = work(asset)
        .catch(() => false)
        .then((done) => {
          if (done) undone.delete(asset.hash)
          open.delete(asset.hash)
          this.late.delete(asset.hash)
        })
      if (waits) await settled
    })
    let timer: ReturnType<typeof setTimeout> | undefined
    await Promise.race([Promise.all(works), new Promise<void>((done) => { timer = setTimeout(done, this.wait) })])
    clearTimeout(timer)
    open.forEach((hash) => this.late.add(hash))
    return [...undone]
  }

  private storeOne({ hash, mime }: Asset): Promise<boolean> {
    let sent = this.put.get(hash)
    if (!sent) {
      sent = (async () => {
        const bytes = await this.doc.invoke<Uint8Array>('assetBytes', hash)
        return (await this.host.put(bytes, mime).catch(() => null)) === hash
      })()
      this.put.set(hash, sent)
      // One that failed is sent again the next time.
      void sent.then((ok) => ok || this.put.delete(hash), () => this.put.delete(hash))
    }
    return sent
  }

  private fetchOne({ hash }: Asset): Promise<boolean> {
    let asked = this.asked.get(hash)
    if (!asked) {
      asked = (async () => {
        const bytes = await this.host.get(hash).catch(() => null)
        return bytes !== null && (await this.doc.invoke<boolean>('addAsset', hash, new Uint8Array(bytes)))
      })()
      this.asked.set(hash, asked)
      const done = () => {
        this.asked.delete(hash)
        // The last of those on their way: the pictures that came are drawn.
        if (!this.asked.size && this.came) {
          this.came = false
          this.events.shown()
        }
      }
      void asked.then((filled) => { this.came ||= filled; done() }, done)
    }
    return asked
  }
}
