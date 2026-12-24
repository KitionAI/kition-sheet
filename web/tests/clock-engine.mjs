// The built engine reads the page's clock and the browser's time zone (kition-sdk's clock, platform
// E24): =TODAY(), =NOW() and a date typed without its year. The test sets both, so it does not
// depend on the day it runs (case regressions/issue-today-fixed-date).
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import init, { SheetDocument } from '../public/engine/kition_sheet_kit.js'

await init({ module_or_path: await readFile(new URL('../public/engine/kition_sheet_kit_bg.wasm', import.meta.url)) })
const run = (doc, command, params) => JSON.parse(doc.execute(command, JSON.stringify(params)))

/** The page's clock at `utc`, `west` minutes west of UTC as getTimezoneOffset answers it. */
function page(utc, west) {
  Date.now = () => Date.parse(utc)
  Date.prototype.getTimezoneOffset = () => west
}

function read(cells) {
  const doc = SheetDocument.create('Clock.xlsx', 800, 600)
  try {
    return Object.entries(cells).map(([cell, input]) => {
      run(doc, 'cell.set', { cell, input })
      return run(doc, 'cell.get', { cell }).value
    })
  } finally {
    doc.free()
  }
}

const cells = {
  A1: '=TEXT(TODAY(),"yyyy-mm-dd")',
  A2: '=TEXT(NOW(),"yyyy-mm-dd hh:mm")',
  // A date typed without its year is this year's.
  A3: '3/5',
  A4: '=YEAR(A3)',
}
// Shanghai: already the next day there.
page('2031-03-04T22:30:00Z', -480)
let [today, now, , year] = read(cells)
assert.equal(today, '2031-03-05')
assert.equal(now, '2031-03-05 06:30')
assert.equal(year, 2031)

// New York: still the old year there.
page('2032-01-01T03:00:00Z', 300)
;[today, now, , year] = read(cells)
assert.equal(today, '2031-12-31')
assert.equal(now, '2031-12-31 22:00')
assert.equal(year, 2031)

// A time zone whose offset counts seconds.
page('2031-03-04T22:30:00Z', -116.93333333333334)
;[today, now] = read(cells)
assert.equal(today, '2031-03-05')
assert.equal(now, '2031-03-05 00:26')

// The clock goes on: the next calculation reads it again.
const doc = SheetDocument.create('Clock.xlsx', 800, 600)
page('2031-03-04T12:00:00Z', 0)
run(doc, 'cell.set', { cell: 'A1', input: '=TEXT(TODAY(),"yyyy-mm-dd")' })
page('2031-03-05T12:00:00Z', 0)
run(doc, 'formula.calculateNow', {})
assert.equal(run(doc, 'cell.get', { cell: 'A1' }).value, '2031-03-05')
doc.free()

console.log('clock: the page\'s date and time, in its time zone')
