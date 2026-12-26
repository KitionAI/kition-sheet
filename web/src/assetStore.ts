/**
 * A workbook's assets (its pictures and the parts it keeps as its file had them) between the engine
 * and the host's store. The workbook's KDM state, and so a `.ksheet`, names them by hash and holds
 * no bytes: a file that names an asset the store does not have shows an empty picture when it is
 * opened again. So the store has an asset before such a file is written, and the engine has it
 * before a file that carries its own pictures is.
 */

/** What is asked of the engine. */
export type AssetEngine = { invoke<T>(method: string, ...args: unknown[]): Promise<T> }

/** The host's store: `null` from `put` and `get` when it did not take or does not have the asset. */
export type AssetHost = {
  put: (bytes: Uint8Array, mime: string) => Promise<string | null>
  get: (hash: string) => Promise<ArrayBuffer | null>
}

type Asset = { hash: string; mime: string; have: boolean }

/** Both ways for one open workbook; an asset on its way is not sent or asked for twice. */
export class WorkbookAssets {
  private readonly put = new Map<string, Promise<boolean>>()
  private readonly asked = new Map<string, Promise<boolean>>()
  private readonly doc: AssetEngine
  private readonly host: AssetHost

  constructor(doc: AssetEngine, host: AssetHost) {
    this.doc = doc
    this.host = host
  }

  private async list(): Promise<Asset[]> {
    return JSON.parse(await this.doc.invoke<string>('assets')) as Asset[]
  }

  /** Puts the assets the workbook has into the store; answers how many it did not take. */
  async store(): Promise<number> {
    const kept = await Promise.all((await this.list()).filter((asset) => asset.have).map((asset) => this.storeOne(asset)))
    return kept.filter((ok) => !ok).length
  }

  /**
   * Before a file that only names the workbook's assets is written: throws, with how many, when the
   * store did not take them all, so no such file is.
   */
  async keep(): Promise<void> {
    const refused = await this.store()
    if (refused) throw new Error(`${refused} of this workbook's pictures and kept parts could not be stored, so no Kition Sheet file was written: it names them and does not hold them.`)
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

  /** Gets the assets the workbook lacks from the store; answers whether pictures it lacked show now. */
  async fetch(): Promise<boolean> {
    const filled = await Promise.all((await this.list()).filter((asset) => !asset.have).map((asset) => this.fetchOne(asset)))
    return filled.some(Boolean)
  }

  private fetchOne({ hash }: Asset): Promise<boolean> {
    let asked = this.asked.get(hash)
    if (!asked) {
      asked = (async () => {
        const bytes = await this.host.get(hash).catch(() => null)
        return bytes !== null && (await this.doc.invoke<boolean>('addAsset', hash, new Uint8Array(bytes)))
      })()
      this.asked.set(hash, asked)
      const done = () => this.asked.delete(hash)
      void asked.then(done, done)
    }
    return asked
  }
}
