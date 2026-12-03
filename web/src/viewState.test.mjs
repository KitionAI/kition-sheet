// The person's view of the workbook (kit-data sheet.md Q9): what is kept, read back and restored.
import test from 'node:test'
import assert from 'node:assert/strict'
import { MAX_ZOOM, parseViewState, restoreOf, viewOf } from './viewStateRules.ts'

const pages = [
  { page: 'sheet:1', name: 'Budget' },
  { page: 'sheet:4', name: 'Notes' },
]

test('reads back a kept view, and nothing else', () => {
  assert.deepEqual(parseViewState({ v: 1, page: 'sheet:4', camera: { x: 120, y: 40, zoom: 1.5 }, active: 'c12' }), {
    v: 1,
    page: 'sheet:4',
    camera: { x: 120, y: 40, zoom: 1.5 },
    active: 'C12',
  })
  assert.equal(parseViewState({ v: 2, page: 'sheet:4' }), null, 'another version')
  assert.equal(parseViewState(null), null)
  assert.equal(parseViewState('x'), null)
  assert.deepEqual(parseViewState({ v: 1, camera: { x: 'a', y: 0, zoom: 1 }, active: 'not a cell' }), { v: 1 })
  assert.deepEqual(parseViewState({ v: 1, camera: { x: -5, y: 3, zoom: 40 } }).camera, { x: 0, y: 3, zoom: MAX_ZOOM })
})

test('restores the kept sheet, camera and cell; a sheet that is gone takes neither', () => {
  const kept = { v: 1, page: 'sheet:4', camera: { x: 10, y: 20, zoom: 1 }, active: 'B7' }
  assert.deepEqual(restoreOf(kept, pages, 'Budget'), { sheet: 'Notes', camera: { x: 10, y: 20, zoom: 1 }, active: 'B7' })
  assert.deepEqual(restoreOf(kept, pages, 'Notes'), { sheet: null, camera: { x: 10, y: 20, zoom: 1 }, active: 'B7' }, 'already shown')
  assert.deepEqual(restoreOf({ ...kept, page: 'sheet:9' }, pages, 'Budget'), { sheet: null, camera: null, active: null })
  assert.deepEqual(restoreOf(null, pages, 'Budget'), { sheet: null, camera: null, active: null }, 'nothing kept: the file\'s view')
})

test('keeps the sheet shown by its id, the camera and the active cell', () => {
  assert.deepEqual(viewOf(pages, 'Notes', { x: 3, y: -1, zoom: 0.8 }, 'A1'), { v: 1, page: 'sheet:4', camera: { x: 3, y: 0, zoom: 0.8 }, active: 'A1' })
  assert.deepEqual(viewOf(pages, 'Gone', null, null), { v: 1 })
})
