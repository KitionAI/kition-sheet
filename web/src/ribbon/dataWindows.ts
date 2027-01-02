import { openAsk } from '../AskDialog'
import { tell } from '../SheetDialogs'
import { listed, isRange, placed } from './answers'
import type { WindowTools } from './useRibbonWindows'

/** What the Data tab's filter and totals are made from. */
export function dataWindows({ state, t, title, answer, does, cellsField, badCells, several }: WindowTools): Record<string, () => unknown> {
  const advancedFilter = () =>
    openAsk({
      title: t('advancedTitle'),
      testId: 'sheet-advanced-filter',
      about: t('advancedAbout'),
      fields: [
        { key: 'range', label: t('advancedList'), value: several ? state.selection : '', hint: t('advancedListHint'), optional: true },
        { key: 'criteria', label: t('advancedCriteria'), hint: t('advancedCriteriaHint') },
        { key: 'copyTo', label: t('advancedCopyTo'), hint: t('advancedCopyToHint'), optional: true },
        { key: 'unique', kind: 'check', label: t('advancedUnique') },
      ],
      start: 'criteria',
      onOk: async ({ range, criteria, copyTo, unique }) => {
        const bad = badCells({ range, criteria, copyTo }, ['copyTo'], ['range', 'criteria'])
        if (bad) return bad
        const found = await answer<{ matched: number }>('data.advancedFilter', { ...(range ? { range } : {}), criteria, ...(copyTo ? { copyTo } : {}), unique: unique === 'true' })
        if (!found) return false
        if (!found.matched) tell(t('advancedTitle'), t('advancedNone'), 'sheet-advanced-filter-none')
        return true
      },
    })

  const consolidate = () =>
    openAsk({
      title: title('data.consolidate'),
      testId: 'sheet-consolidate',
      about: t('consolidateAbout'),
      fields: [
        { key: 'sources', kind: 'text', label: t('consolidateSources'), value: state.selection.includes(':') ? state.selection.split(',').map((area) => placed(state.sheet, area)).join('\n') : '', hint: t('consolidateSourcesHint') },
        { key: 'function', kind: 'choice', label: t('consolidateFunction'), choices: ['sum', 'count', 'average', 'max', 'min', 'product', 'countNums'].map((name) => ({ value: name, label: t(`total:${name}`) })) },
        cellsField('destination', state.selection.includes(':') ? '' : state.active),
        { key: 'topRow', kind: 'check', label: t('consolidateTopRow') },
        { key: 'leftColumn', kind: 'check', label: t('consolidateLeftColumn') },
      ],
      start: 'sources',
      onOk: async ({ sources, function: by, destination, topRow, leftColumn }) => {
        const places = listed(sources)
        const none = places.find((place) => !isRange(place))
        if (none != null) return t('askNotRange', { text: none })
        return badCells({ destination }, ['destination']) ?? does('data.consolidate', { sources: places, function: by, destination, topRow: topRow === 'true', leftColumn: leftColumn === 'true' })
      },
    })

  return {
    'data.advancedFilter': advancedFilter,
    'data.consolidate': consolidate,
  }
}
