// What one event costs the editor: how many times the
// grid is drawn (a frame starts where the rendered grid is copied onto the canvas) and how many
// messages go to the engine's worker, per click, per arrow key, per typed character and per move of
// a drag; that the editor draws nothing while nothing happens; and that the first entry in a large
// file just opened takes no longer than the next ones (its KDM state is made once the file is drawn, not at that entry). A person's mouse and keyboard; the counts are read in the
// editor's frame. Counts and ratios, never milliseconds.
// node tests/hand/roundtrips.mjs [chromium|webkit] [segment…]   (ROUNDTRIPS_DETAIL=1 lists each message)
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

/** Starts counting frames and engine messages in the editor's frame (once), and zeroes the counts. */
const count = (e) =>
  e.frame().evaluate(() => {
    if (!window.__trips) {
      const trips = (window.__trips = { frames: 0, last: 0, sent: [], back: 0, frameAt: [] })
      const P = CanvasRenderingContext2D.prototype
      for (const name of ['drawImage', 'putImageData']) {
        const original = P[name]
        P[name] = function (...args) {
          // The pinned bands and the cells are copied in one after another: one frame.
          if (this.canvas?.classList?.contains('kui-canvas-surface')) {
            const now = performance.now()
            if (now - trips.last > 3) {
              trips.frames += 1
              trips.frameAt.push(Math.round(now))
            }
            trips.last = now
          }
          return original.apply(this, args)
        }
      }
      const post = Worker.prototype.postMessage
      const heard = new WeakSet()
      Worker.prototype.postMessage = function (message, ...rest) {
        if (!heard.has(this)) {
          heard.add(this)
          this.addEventListener('message', () => (trips.back += 1))
        }
        const request = message?.request ?? {}
        // The test's own reads (the development host's inspect and commands) are not the editor's: an
        // inspect (`ai/inspect`) reads `file.inspect` and the document's `summary`, which nothing else asks.
        if (request.method === 'modelReply' || request.method === 'summary' || (request.method === 'execute' && request.command === 'file.inspect')) return post.call(this, message, ...rest)
        const what = request.method === 'tool' ? `tool.${request.name}${request.name === 'pointer' ? `:${/"action":"(\w+)"/.exec(String(request.args?.[0]))?.[1]}` : ''}` : request.method === 'execute' ? `execute ${request.command}` : request.method === 'render' && process.env.ROUNDTRIPS_DETAIL ? `render ${request.x},${request.y} ${request.width}x${request.height}` : String(request.method)
        trips.sent.push([Math.round(performance.now()), what])
        return post.call(this, message, ...rest)
      }
    }
    const trips = window.__trips
    trips.frames = 0
    trips.sent = []
    trips.back = 0
    trips.frameAt = []
  })
const read = async (e) => {
  await count.started?.has(e) || (await count(e), (count.started ??= new WeakSet()).add(e))
  return e.frame().evaluate(() => ({ ...window.__trips, sent: [...window.__trips.sent], frameAt: [...window.__trips.frameAt] }))
}
/** Waits until nothing has been drawn or sent for `quiet` ms. */
async function settle(e, quiet = 400) {
  let before = ''
  for (let i = 0; i < 40; i += 1) {
    await e.wait(quiet)
    const now = await read(e)
    const key = `${now.frames}|${now.sent.length}`
    if (key === before) return
    before = key
  }
}
/** Per event: frames and messages to the engine, the worst and the average over `events`. */
async function per(e, events, act) {
  const frames = []
  const sent = []
  const lists = []
  let commentReads = 0
  for (let i = 0; i < events; i += 1) {
    await count(e)
    await act(i)
    await settle(e, 250)
    const got = await read(e)
    frames.push(got.frames)
    sent.push(got.sent.length)
    commentReads += got.sent.filter(([, what]) => what === 'execute comment.list').length
    lists.push(got.sent.map(([, what]) => what).join(', '))
    if (process.env.ROUNDTRIPS_TIMES && i === events - 1) {
      const t0 = Math.min(...got.sent.map(([t]) => t), ...got.frameAt)
      console.log('timeline', JSON.stringify([...got.sent.map(([t, w]) => [t - t0, w]), ...got.frameAt.map((t) => [t - t0, 'FRAME'])].sort((a, b) => a[0] - b[0])))
    }
  }
  const most = (list) => Math.max(...list)
  const mean = (list) => +(list.reduce((a, b) => a + b, 0) / list.length).toFixed(2)
  const result = { commentReads, frames: { most: most(frames), mean: mean(frames) }, sent: { most: most(sent), mean: mean(sent) } }
  if (process.env.ROUNDTRIPS_DETAIL) console.log(JSON.stringify({ ...result, lists: [...new Set(lists)] }, null, 1))
  return result
}

const list = [
  ['click-round-trips', async (e) => {
    await e.home()
    await e.click('B2')
    await settle(e)
    const cells = ['C3', 'D5', 'B7', 'E4', 'F8', 'C9', 'G3', 'D10']
    const points = []
    for (const cell of cells) points.push(await e.cellPoint(cell))
    const result = await per(e, cells.length, async (i) => {
      const at = points[i]
      await e.page.mouse.move(at.x, at.y)
      await e.page.mouse.down()
      await e.page.mouse.up()
      await e.until(async () => (await e.details()).active === cells[i], 30, 20)
    })
    console.log(`click: ${JSON.stringify(result)}`)
    assert(result.frames.most <= 3, `a click draws the grid at most 3 times: ${JSON.stringify(result)}`)
    assert.equal(result.commentReads, 0, 'moving the selection never reads comment.list')
    // The hover, the press, the release, then kit-editor's disabledCommands and toolState after
    // the change: 4 needs kit-editor to skip toolState after the person's own gesture
    // (kition-sdk S5), so this holds what the kit has now.
    assert(result.sent.most <= 5, `a click sends the engine at most 5 messages: ${JSON.stringify(result)}`)
  }],
  ['arrow-round-trips', async (e) => {
    await e.click('B2')
    await settle(e)
    const result = await per(e, 8, async () => {
      await e.page.keyboard.press('ArrowDown')
    })
    console.log(`arrow: ${JSON.stringify(result)}`)
    assert(result.frames.most <= 2, `an arrow key draws the grid at most twice: ${JSON.stringify(result)}`)
  }],
  ['typing-round-trips', async (e) => {
    await e.click('H12')
    await settle(e)
    const text = 'abcdefgh'
    const result = await per(e, text.length, async (i) => {
      await e.page.keyboard.type(text[i])
    })
    await e.page.keyboard.press('Escape')
    console.log(`typing: ${JSON.stringify(result)}`)
    assert(result.frames.most <= 3, `a typed character draws the grid at most 3 times: ${JSON.stringify(result)}`)
  }],
  ['drag-round-trips', async (e) => {
    await e.click('B3')
    await settle(e)
    const from = await e.cellPoint('B3')
    await e.page.mouse.move(from.x, from.y)
    await e.page.mouse.down()
    await settle(e, 200)
    const result = await per(e, 12, async (i) => {
      await e.page.mouse.move(from.x + 23 * (i + 1), from.y + 9 * (i + 1))
    })
    await e.page.mouse.up()
    console.log(`drag: ${JSON.stringify(result)}`)
    assert(result.frames.most <= 2, `a move of a drag draws the grid at most twice: ${JSON.stringify(result)}`)
  }],
  ['idle-round-trips', async (e) => {
    await e.click('B2')
    await settle(e)
    await count(e)
    await e.wait(2000)
    const got = await read(e)
    console.log(`idle: ${JSON.stringify({ frames: got.frames, sent: got.sent.length })}`)
    assert.equal(got.frames, 0, 'nothing is drawn while nothing happens')
  }],
  ['first-entry-round-trips', async (e) => {
    // Setup: 4,000 rows × 5 columns of numbers, saved, and the file opened again (a fresh KDM state).
    const values = Array.from({ length: 4000 }, (_, row) => Array.from({ length: 5 }, (_, col) => row * 5 + col))
    await e.agent([{ command: 'range.setValues', params: { range: 'A1', values } }])
    const was = await e.page.evaluate(() => window.devHost.files.get('Sample.xlsx')?.version ?? 0)
    await e.kit.getByTestId('sheet-save').click()
    await e.until(async () => (await e.page.evaluate(() => window.devHost.files.get('Sample.xlsx')?.version ?? 0)) > was, 100)
    await e.page.evaluate(async () => {
      const file = window.devHost.files.get('Sample.xlsx')
      document.getElementById('status').textContent = ''
      await window.devHost.open('Large.xlsx', file.bytes.slice(0))
    })
    await e.page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60_000 })
    await e.until(() => e.kit.getByTestId('kit-canvas-surface').isVisible())
    // A person looks at the file before typing.
    await e.wait(3000)
    await e.click('G2')
    const times = []
    for (let i = 0; i < 3; i += 1) {
      await e.page.keyboard.type(String(7 + i))
      const started = Date.now()
      await e.page.keyboard.press('Enter')
      await e.until(async () => (await e.details()).active === `G${3 + i}`, 300, 10)
      times.push(Date.now() - started)
    }
    console.log(`first entry: ${JSON.stringify(times)}`)
    assert.equal(await e.value('G3'), 8)
    assert(times[0] <= 5 * Math.max(times[1], times[2], 40), `the first entry takes no more than 5 times the next: ${JSON.stringify(times)}`)
  }],
]

await segments('roundtrips', list, (which) => open({ which }))
