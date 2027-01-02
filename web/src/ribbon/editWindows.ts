import { base64, toast } from '@kition/base/editor'
import { openAsk, type AskField } from '../AskDialog'
import { tell } from '../SheetDialogs'
import { isRange, spansOf } from './answers'
import type { WindowTools } from './useRibbonWindows'

/** The kinds of picture the engine reads. */
const PICTURES = ['png', 'jpg', 'jpeg']
const SPECIAL = ['blanks', 'constants', 'formulas', 'numbers', 'text', 'errors', 'comments', 'conditionalFormats', 'dataValidation', 'visible', 'currentRegion', 'lastCell']
const DATE_UNITS = ['day', 'weekday', 'month', 'year']

/** Insert Picture and Link, the Home tab's Go To Special and Series, and the comments there may be none of. */
export function editWindows({ editor: { run, host }, state, t, title, answer, does }: WindowTools): Record<string, () => unknown> {
  const choices = (prefix: string, values: string[]) => values.map((value) => ({ value, label: t(`${prefix}:${value}`) }))

  /** A picture of the workspace, which the host lets the person choose. */
  const picture = async () => {
    try {
      const path = await host.pick('picture', PICTURES)
      if (!path) return
      const { bytes } = await host.files.read(path)
      await run('image.insert', { base64: base64(bytes) })
    } catch (error) {
      toast('error', title('image.insert'), error instanceof Error ? error.message : String(error))
    }
  }

  const link = async () => {
    type Held = { text: string; hyperlink: { target: string; tooltip?: string } | null }
    const held = await answer<Held>('cell.get', { cell: state.active })
    if (!held) return
    const { text: shown, hyperlink: there } = held
    openAsk({
      title: title('link.insert'),
      testId: 'sheet-link',
      about: t('linkAbout', { cell: state.active }),
      fields: [
        { key: 'target', label: t('linkTarget'), value: there?.target ?? '', hint: t('linkTargetHint') },
        { key: 'text', label: t('linkText'), value: shown, hint: t('linkTextHint'), optional: true },
        { key: 'tooltip', label: t('linkTip'), value: there?.tooltip ?? '', hint: t('askOptional'), optional: true },
      ],
      start: 'target',
      onOk: async ({ target, text, tooltip }) => {
        // Nothing to change, so the cell keeps its link as the file has it.
        if (there && target === there.target && text === shown.trim() && tooltip === (there.tooltip ?? '')) return true
        // A cell keeps its value (a number, a formula) unless another text is asked for.
        return does('link.insert', { cell: state.active, target, ...(text && text !== shown.trim() ? { text } : {}), ...(tooltip ? { tooltip } : {}) })
      },
      also: there ? { id: 'remove', label: t('linkRemove'), run: () => run('link.insert', { cell: state.active, remove: true }) } : undefined,
    })
  }

  const special = () =>
    openAsk({
      title: title('edit.goToSpecial'),
      testId: 'sheet-go-to-special',
      about: t('specialAbout'),
      fields: [{ key: 'kind', kind: 'choice', label: t('specialSelect'), choices: choices('special', SPECIAL) }],
      onOk: ({ kind }) => does('edit.goToSpecial', { kind }),
    })

  const series = () => {
    const range = state.selection.split(',')[0]
    const [[left, right]] = spansOf(range, false)
    const [[top, bottom]] = spansOf(range, true)
    const isDate = ({ kind }: Record<string, string>) => kind === 'date'
    const counts = ({ kind }: Record<string, string>) => kind !== 'autofill'
    const number = (key: string, value: string, more: Partial<AskField>): AskField => ({ key, kind: 'number', label: t(`series:${key}`), value, when: counts, ...more })
    openAsk({
      title: t('seriesTitle'),
      testId: 'sheet-series',
      about: t('seriesAbout'),
      fields: [
        { key: 'range', label: t('seriesRange'), value: range, hint: t('askRangeHint') },
        { key: 'direction', kind: 'choice', label: t('seriesDirection'), value: right - left > bottom - top ? 'rows' : 'columns', choices: choices('series', ['columns', 'rows']) },
        { key: 'kind', kind: 'choice', label: t('ask:kind'), choices: choices('series', ['linear', 'growth', 'date', 'autofill']) },
        { key: 'dateUnit', kind: 'choice', label: t('seriesDateUnit'), choices: choices('series', DATE_UNITS), when: isDate },
        number('step', '1', {}),
        number('stop', '', { optional: true, hint: t('seriesStopHint') }),
      ],
      start: 'step',
      onOk: async ({ range, direction, kind, dateUnit, step, stop }) => {
        if (!isRange(range)) return t('askNotRange', { text: range })
        if (!range.includes(':')) return t('seriesOneCell')
        if ([step, stop].some((value) => value && !Number.isFinite(Number(value)))) return t('askNumber')
        const first = range.replace(/:[^!]*$/, '')
        const held = kind === 'autofill' ? null : await answer<{ value: unknown }>('cell.get', { cell: first })
        // The series goes on from a number: without one, the cells stayed empty.
        if (held && typeof held.value !== 'number') return t('seriesNoStart', { cell: first })
        return does('edit.fillSeries', { range, direction, kind, ...(dateUnit ? { dateUnit } : {}), ...(step ? { step: Number(step) } : {}), ...(stop ? { stop: Number(stop) } : {}) })
      },
    })
  }

  /** The next comment or the one before, or that there is none. */
  const comment = async (id: 'comment.next' | 'comment.previous') => {
    const found = await answer<{ id?: string } | null>(id)
    if (!found?.id) tell(title(id), t('commentsNone'), 'sheet-no-comments')
  }
  const notes = async () => {
    const threads = state.notesShown ? [] : ((await answer<Array<{ note?: boolean }>>('comment.list')) ?? [])
    if (state.notesShown || threads.some((thread) => thread.note)) await run('view.notes', {})
    else tell(title('view.notes'), t('notesNone'), 'sheet-no-notes')
  }

  return {
    'image.insert': picture,
    'link.insert': link,
    'edit.goToSpecial': special,
    'edit.fillSeries': series,
    'comment.next': () => comment('comment.next'),
    'comment.previous': () => comment('comment.previous'),
    'view.notes': notes,
  }
}
