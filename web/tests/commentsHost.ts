/**
 * A host that offers to keep comment threads itself, as Kition One does (Kit UI protocol 2.6
 * section 7k, `KitEmbed 1.7` EM29 and EM30), for `tests/comments.mjs`: it serves `comment.create`
 * (a new thread), shows its threads to the kit (`comments/show`) and hears a marker clicked
 * (`comments/activated`). Only `?comments=host` opts into host-managed threads.
 * It keeps the workbook's replica beside the file (capability `replica`), as One's managed
 * documents always have one, and the bytes a save writes.
 *
 * `?role=viewer|commenter` opens the document as that person; `?comments=0` opens it in a host that
 * offers no comment threads. `window.commentHostSeed` (set before the page loads) opens a file,
 * replica and threads another page saved (`commentHost.saved()`).
 */
import { mountKit, type KitConnection } from '@kition/sdk/host'
import type { KitCommentAnchor, KitShownThread } from '@kition/sdk/protocol'

type Seed = { file: string; version: string; snapshot: string; blobs: string; threads: KitShownThread[] }

const query = new URLSearchParams(location.search)
const role = query.get('role')
const keepsComments = query.get('comments') !== '0'
const hostComments = query.get('comments') === 'host'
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
let connection: KitConnection | null = null
let file = seed ? decode(seed.file) : await (await fetch('../sample/Sample.xlsx')).arrayBuffer()
let version = seed?.version ?? '1'
let replica: { snapshot: ArrayBuffer; blobs: ArrayBuffer; fileStamp: string } | null = seed ? { snapshot: decode(seed.snapshot), blobs: decode(seed.blobs), fileStamp: seed.version } : null

const show = () => connection?.showComments(threads.map((thread) => ({ ...thread, anchor: { ...thread.anchor } })))

let restoreView!: () => void
const savedView = new Promise<void>(resolve => { restoreView = resolve })
const host = {
  restoreView,
  threads,
  created,
  activated,
  connection: () => connection,
  show,
  /** The file, its replica and the threads, for another page to open (`commentHostSeed`). */
  saved: (): Seed | null => (replica ? { file: encode(file), version, snapshot: encode(replica.snapshot), blobs: encode(replica.blobs), threads } : null),
}
;(window as unknown as { commentHost: typeof host }).commentHost = host

const readOnly = role === 'viewer' || role === 'commenter'
frame.src = `../index.html?${Date.now()}`
connection = await mountKit(frame, {
  origin: location.origin,
  host: { name: 'Comment test host', version: '1' },
  document: {
    path: 'Sample.xlsx',
    name: 'Sample.xlsx',
    bytes: file.slice(0),
    version,
    ...(readOnly ? { readOnly: true, comments: { me: `test-${role}`, name: role ?? '', canComment: !hostComments && role === 'commenter', othersReadOnly: true } } : {}),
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
    replicaRead: () => hostComments ? null : replica,
    replicaWrite: ({ snapshot, blobs, fileStamp }) => {
      replica = { snapshot, blobs, fileStamp }
    },
    changed: () => {},
    ...(query.has('deferView') ? { viewState: {
      read: async () => {
        await savedView
        return { state: { v: 1, active: 'F8', camera: { x: 0, y: 0, zoom: 1 } } }
      },
      write: () => {},
    } } : {}),
    ...(keepsComments
      ? {
          services: {
            'comment.create': ({ anchor, text }) => {
              created.push({ anchor, text })
              const id = `thread-${threads.length + 1}`
              threads.push({ id, anchor, resolved: false, count: 1 })
              // As One does: the panel posts, then the editor shows the open threads again.
              queueMicrotask(show)
              return { thread: id }
            },
          },
          comments: {
            activated: (id: string) => activated.push(id),
            ...(hostComments ? { mode: 'host' as const, canCreate: role !== 'viewer' } : {}),
          },
        }
      : {}),
  },
})
// As One's editor does after every read: the open threads, to a kit opened again too.
show()
status.textContent = 'open'
