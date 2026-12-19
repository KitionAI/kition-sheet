/**
 * A host that offers to keep comment threads itself, as Kition One does (Kit UI protocol 2.6
 * section 7k, `KitEmbed 1.7` EM29 and EM30), for `tests/comments.mjs`: it serves `comment.create`
 * (a new thread), shows its threads to the kit (`comments/show`) and hears a marker clicked
 * (`comments/activated`). The Sheet kit takes no part in it: comments are the workbook's own (Q3).
 * It keeps the workbook's KDM state beside the file (capability `kdm-state`), as One's managed
 * documents always have one, and the bytes a save writes.
 *
 * `?role=viewer|commenter` opens the document as that person; `?comments=0` opens it in a host that
 * offers no comment threads. `window.commentHostSeed` (set before the page loads) opens a file,
 * KDM state and threads another page saved (`commentHost.saved()`); with `?replica=0`, the file alone,
 * as an application that keeps no KDM state opens it.
 *
 * `?file=csv` opens `Budget.csv`, a plain-text file that takes no comment, in place of `Sample.xlsx`.
 *
 * `?me=<id>&name=<name>` gives an editor the host's identity (`document.comments`); `?people=1`
 * offers the people services: `people.mention` finds the document's people (`commentHost.people`)
 * whose name holds the query, and `people.notify` records each notice (`commentHost.notices`).
 */
import { mountKit, type KitConnection } from '@kition/sdk/host'
import type { KitCommentAnchor, KitShownThread } from '@kition/sdk/protocol'

type Seed = { file: string; version: string; snapshot: string; blobs: string; threads: KitShownThread[] }

const query = new URLSearchParams(location.search)
const role = query.get('role')
const keepsComments = query.get('comments') !== '0'
const me = query.get('me')
const offersPeople = query.get('people') === '1'
const status = document.getElementById('status') as HTMLElement
const frame = document.getElementById('kit') as HTMLIFrameElement
const seed = (window as unknown as { commentHostSeed?: Seed }).commentHostSeed

const encode = (bytes: ArrayBuffer) => {
  let text = ''
  for (const byte of new Uint8Array(bytes)) text += String.fromCharCode(byte)
  return btoa(text)
}
const decode = (text: string) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0)).buffer

const threads: KitShownThread[] = seed?.threads ?? []
const created: Array<{ anchor: KitCommentAnchor; text?: string }> = []
const activated: string[] = []
const people = [
  { id: 'user:ada', name: 'Ada Park' },
  { id: 'user:bo', name: 'Bo Chen' },
  { id: 'user:cy', name: 'Cy Lee' },
]
const mentionQueries: string[] = []
const notices: Array<{ people: string[]; message: string; anchor?: KitCommentAnchor }> = []
let connection: KitConnection | null = null
const csv = query.get('file') === 'csv'
const fileName = csv ? 'Budget.csv' : 'Sample.xlsx'
let file = seed ? decode(seed.file) : csv ? new TextEncoder().encode('Item,Cost\nRent,1200\nFood,450\n').buffer : await (await fetch('../sample/Sample.xlsx')).arrayBuffer()
let version = seed?.version ?? '1'
let kdmState: { snapshot: ArrayBuffer; blobs: ArrayBuffer; fileStamp: string } | null = seed && query.get('replica') !== '0' ? { snapshot: decode(seed.snapshot), blobs: decode(seed.blobs), fileStamp: seed.version } : null

const show = () => connection?.showComments(threads.map((thread) => ({ ...thread, anchor: { ...thread.anchor } })))

const host = {
  threads,
  created,
  activated,
  people,
  mentionQueries,
  notices,
  connection: () => connection,
  show,
  /** The file, its KDM state and the threads, for another page to open (`commentHostSeed`). */
  saved: (): Seed | null => (kdmState ? { file: encode(file), version, snapshot: encode(kdmState.snapshot), blobs: encode(kdmState.blobs), threads } : null),
}
;(window as unknown as { commentHost: typeof host }).commentHost = host

const readOnly = role === 'viewer' || role === 'commenter'
frame.src = `../index.html?${Date.now()}`
connection = await mountKit(frame, {
  origin: location.origin,
  host: { name: 'Comment test host', version: '1' },
  document: {
    path: fileName,
    name: fileName,
    bytes: file.slice(0),
    version,
    ...(readOnly ? { readOnly: true, comments: { me: `test-${role}`, name: role ?? '', canComment: role === 'commenter', othersReadOnly: true } } : {}),
    ...(!readOnly && me ? { comments: { me, name: query.get('name') ?? me, canComment: true, othersReadOnly: true } } : {}),
  },
  theme: { colorScheme: 'light', tokens: {} },
  locale: 'en-US',
  shortcuts: [],
  ui: { modes: { allowed: ['classic'], default: 'classic' } },
  handlers: {
    read: () => ({ bytes: file.slice(0), version, size: file.byteLength }),
    stamp: () => ({ version }),
    write: ({ path, bytes }) => {
      file = bytes
      version = String(Number(version) + 1)
      return { path, version }
    },
    kdmStateRead: () => kdmState,
    kdmStateWrite: ({ snapshot, blobs, fileStamp }) => {
      kdmState = { snapshot, blobs, fileStamp }
    },
    changed: () => {},
    services: {
      ...(keepsComments
        ? {
            'comment.create': ({ anchor, text }) => {
              created.push({ anchor, text })
              const id = `thread-${threads.length + 1}`
              threads.push({ id, anchor, resolved: false, count: 1 })
              // As One does: the panel posts, then the editor shows the open threads again.
              queueMicrotask(show)
              return { thread: id }
            },
          }
        : {}),
      ...(offersPeople
        ? {
            'people.mention': ({ query: asked, limit }) => {
              mentionQueries.push(asked)
              const found = people.filter((person) => person.name.toLowerCase().includes(asked.toLowerCase()))
              return { people: found.slice(0, limit ?? found.length) }
            },
            'people.notify': ({ people: told, message, anchor }) => {
              notices.push({ people: [...told], message, ...(anchor ? { anchor } : {}) })
              return { notified: [...told] }
            },
          }
        : {}),
    },
    ...(keepsComments ? { comments: { activated: (id: string) => activated.push(id) } } : {}),
  },
})
// As One's editor does after every read: the open threads, to a kit opened again too.
show()
status.textContent = 'open'
