/**
 * A picture on the clipboard or dropped on the grid: image bytes (a screenshot, an image file, a
 * browser's Copy Image) or a web page's `<img>` whose source is a `data:` URL. It goes in at the
 * selected cell through `image.insert`, which puts its bytes into the host's asset store
 * (`assets.ts`). Text on the clipboard is pasted as text: a picture is taken only when there is
 * none.
 */
import { base64 } from '@kition/base/editor'

export type Picture = { base64: string; mime: string }

const isImage = (type: string) => type.startsWith('image/') && type !== 'image/svg+xml'

/** The first `<img src="data:image/…;base64,…">` of `html`. */
export function pictureInHtml(html: string): Picture | null {
  const found = /<img\b[^>]*?\bsrc\s*=\s*(["'])data:(image\/[\w.+-]+);base64,([^"']+)\1/i.exec(html)
  if (!found || !isImage(found[2].toLowerCase())) return null
  return { mime: found[2].toLowerCase(), base64: found[3].replace(/\s+/g, '') }
}

/** The picture a paste or a drop carries, when it carries no text. */
export async function pictureIn(data: DataTransfer): Promise<Picture | null> {
  if (data.getData('text/plain').trim()) return null
  const file = [...data.files].find((entry) => isImage(entry.type))
  if (file) return { mime: file.type, base64: base64(await file.arrayBuffer()) }
  return pictureInHtml(data.getData('text/html'))
}

/** The picture of the system clipboard's items (`navigator.clipboard.read()`), when it has no text. */
export async function pictureInItems(items: readonly ClipboardItem[], text: string, html: string): Promise<Picture | null> {
  if (text.trim()) return null
  for (const item of items) {
    const type = item.types.find(isImage)
    if (type) return { mime: type, base64: base64(await (await item.getType(type)).arrayBuffer()) }
  }
  return pictureInHtml(html)
}
