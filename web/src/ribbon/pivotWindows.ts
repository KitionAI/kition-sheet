import type { KitEditor } from '@kition/base/editor'
import { openAsk } from '../AskDialog'
import { openAnswer } from '../AnswerDialog'
import type { Pivot, PivotValueField } from '../pivotFields'
import { runPivot } from '../pivotRun'
import type { WindowTools } from './useRibbonWindows'

/** What a value field can be made of its source's numbers, and shown as: `pivot.valueSettings`' words. */
const FUNCTIONS = ['sum', 'count', 'average', 'max', 'min', 'product', 'countNumbers', 'stdDev', 'stdDevP', 'var', 'varP']
const SHOWN_AS = ['normal', 'percentOfGrandTotal', 'percentOfColumnTotal', 'percentOfRowTotal', 'runningTotal', 'rank']

type Editor = Pick<KitEditor, 'session' | 'report' | 't'>

/** A source as a person reads it: `Sales!$A$1:$E$49` → `Sales!A1:E49` (a sheet's name keeps its `$`). */
const plain = (source: string) => {
  const at = source.lastIndexOf('!') + 1
  return source.slice(0, at) + source.slice(at).replaceAll('$', '')
}

/** Value Field Settings: a value's heading, how it is worked out, how it is shown, and its number format. */
export function openValueSettings(editor: Editor, pivot: Pivot, value: PivotValueField) {
  const { t } = editor
  const was = { name: value.name, function: value.function, showAs: value.showAs, numberFormat: value.numberFormat ?? '' }
  openAsk({
    title: t('pivotValueTitle', { field: value.field }),
    testId: 'sheet-pivot-value',
    fields: [
      { key: 'function', kind: 'choice', label: t('pivotFunction'), value: was.function, choices: FUNCTIONS.map((name) => ({ value: name, label: t(`pivotFunction:${name}`) })) },
      { key: 'showAs', kind: 'choice', label: t('pivotShowAs'), value: was.showAs, choices: SHOWN_AS.map((name) => ({ value: name, label: t(`pivotShowAs:${name}`) })) },
      { key: 'name', label: t('pivotValueName'), value: was.name },
      { key: 'numberFormat', label: t('pivotNumberFormat'), value: was.numberFormat, hint: '#,##0.00', optional: true },
    ],
    start: 'function',
    onOk: async (values) => {
      // Only what changed: a heading the table made up follows the function, one typed here stays.
      const changed = Object.fromEntries(Object.entries(was).flatMap(([key, held]) => (values[key] === held ? [] : [[key, key === 'numberFormat' ? values[key] || null : values[key]]])))
      if (!Object.keys(changed).length) return true
      return runPivot(editor, { command: 'pivot.valueSettings', params: { pivot: pivot.id, field: value.name, ...changed } })
    },
  })
}

/** Change Data Source: the cells, or the table, a pivot table is made of. */
export function openChangeSource(editor: Editor, pivot: Pick<Pivot, 'id' | 'source'>) {
  const { t } = editor
  openAsk({
    title: t('pivotChangeSource'),
    testId: 'sheet-pivot-source',
    about: t('pivotSourceAbout'),
    fields: [{ key: 'source', label: t('pivotSource'), value: plain(pivot.source), hint: t('pivotSourceHint') }],
    onOk: async ({ source }) => (source === plain(pivot.source) ? true : runPivot(editor, { command: 'pivot.changeSource', params: { pivot: pivot.id, source } })),
  })
}

/** The windows of the pivot commands that need values. */
export function pivotWindows({ editor, state, t, title, answer, badCells }: WindowTools): Record<string, () => unknown> {
  const active = () => answer<Pivot>('pivot.fields', state.pivotInfo ? { pivot: state.pivotInfo.id } : {})
  return {
    /** Pivot table: what it is made of, and where it goes. Its fields are chosen in the panel it opens with. */
    'pivot.insert': async () => {
      // The table or the block the selection is in, as the engine finds it; nothing when it is on empty cells.
      const found = await editor.query<{ source: string }>('pivot.recommended')
      openAsk({
        title: title('pivot.insert'),
        testId: 'sheet-pivot-insert',
        about: t('pivotSourceAbout'),
        fields: [
          { key: 'source', label: t('pivotSource'), value: found ? plain(found.source) : '', hint: t('pivotSourceHint') },
          { key: 'place', kind: 'choice', label: t('pivotPlace'), choices: [{ value: 'new', label: t('pivotPlace:new') }, { value: 'here', label: t('pivotPlace:here') }] },
          { key: 'cell', label: t('pivotPlaceCell'), hint: t('askCellHint'), when: ({ place }) => place === 'here' },
        ],
        onOk: async ({ source, place, cell }) => (place === 'here' && badCells({ cell }, ['cell'])) || runPivot(editor, { command: 'pivot.insert', params: { source, destination: place === 'here' ? cell : 'new' } }),
      })
    },
    'pivot.changeSource': async () => {
      const pivot = await active()
      if (pivot) openChangeSource(editor, pivot)
    },
    'pivot.valueSettings': async () => {
      const pivot = await active()
      if (!pivot) return
      if (pivot.values.length === 1) return openValueSettings(editor, pivot, pivot.values[0])
      openAnswer({
        title: t('pivotValueSettings'),
        testId: 'sheet-pivot-values',
        rows: pivot.values.map((value, index) => ({ key: String(index), label: value.name })),
        none: t('pivotNoValues'),
        actions: pivot.values.length ? [{ id: 'settings', label: t('pivotSettings'), run: (key) => openValueSettings(editor, pivot, pivot.values[Number(key)]) }] : [],
      })
    },
  }
}
