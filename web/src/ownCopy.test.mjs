// A paste says when the text on the clipboard is another application's, also when it is the same
// text the editor copied: a cut is completed by its own paste only.
import test from 'node:test'
import assert from 'node:assert/strict'
import { OwnCopy } from './ownCopy.ts'

test('plain text copied elsewhere after a copy is not the copy', () => {
  const own = new OwnCopy()
  own.wrote(true)
  assert.deepEqual(own.pasted('2', '<table data-kition-sheet="x">'), { html: '<table data-kition-sheet="x">' }, 'its own copy')
  own.leave()
  assert.deepEqual(own.pasted('2', ''), { html: '' }, 'the same text from a text editor')
  assert.deepEqual(own.pasted('2', '<b>2</b>'), { html: '<b>2</b>' }, 'the same text from a web page')
  own.wrote(true)
  assert.deepEqual(own.pasted('2', ''), {}, 'copied here again')
})

test('nothing is said where nothing is known', () => {
  const own = new OwnCopy()
  own.leave()
  assert.deepEqual(own.pasted('2', ''), {}, 'nothing was copied here')
  own.wrote(false)
  own.leave()
  assert.deepEqual(own.pasted('2', ''), {}, 'the copy was too large for its HTML, or went as text')
  own.wrote(true)
  own.leave()
  assert.deepEqual(own.pasted('2', null), {}, 'the browser gave the text alone')
  assert.deepEqual(own.pasted('', ''), {}, 'an empty clipboard')
})
