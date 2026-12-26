/**
 * Whether the system clipboard still holds what the editor put there. The engine takes a paste whose
 * text is the text it copied for its own copy, and completes a cut with it. Another application may
 * have put the same text there since: then the clipboard's HTML is not the editor's (the engine sees
 * that), or there is none, which only the page knows.
 */
export class OwnCopy {
  /** The last copy or cut put its HTML table on the clipboard. */
  #withHtml = false
  /** The person was elsewhere since, where the clipboard may have been written. */
  #left = false

  /** The editor wrote the clipboard. */
  wrote(withHtml: boolean) {
    this.#withHtml = withHtml
    this.#left = false
  }

  /** The person went to another window or frame. */
  leave() {
    this.#left = true
  }

  /**
   * What `edit.paste` is told of the clipboard's HTML: an empty one says that the text is another
   * application's. `null`: the browser gave the text alone, so nothing is known of its HTML. A
   * browser that never keeps the HTML shows none of the editor's own either, so without the person
   * leaving nothing is said.
   */
  pasted(text: string, html: string | null): { html?: string } {
    if (html) return { html }
    return text && html === '' && this.#withHtml && this.#left ? { html: '' } : {}
  }
}
