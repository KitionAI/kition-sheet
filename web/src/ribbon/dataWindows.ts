import { toast } from '@kition/base/editor'
import { openAnswer } from '../AnswerDialog'
import { openAsk } from '../AskDialog'
import { backToGrid } from '../sheet'
import { askConfirm, tell } from '../SheetDialogs'
import { cellsOf, listed, isRange, placed, spansOf, stillAt } from './answers'
import { ruleText, type Rule } from './ruleText'
import type { WindowTools } from './useRibbonWindows'

/** The cells a scenario keeps, at most (the engine's limit). */
const MAX_CHANGING = 32

type Scenario = { name: string; changing: string; values: unknown[]; comment?: string }
type Value = string | number | boolean | null

/** The Data tab's windows, and the rules of Conditional Formatting: lists to work on, and what a filter or a total is made from. */
export function dataWindows({ editor: { run, enabled, host }, state, t, title, answer, does, say, may, goTo, cellsField, badCells, several }: WindowTools): Record<string, () => unknown> {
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

  /** Deletes the repeated rows, and tells how many there were: none look the same as some. */
  const duplicates = async (id: 'data.removeDuplicates' | 'table.removeDuplicates') => {
    const found = await answer<{ removed: number }>(id, {})
    if (found) say(id, t(found.removed ? 'duplicatesRemoved' : 'duplicatesNone', { count: found.removed }))
  }

  /** Clears or applies again the sheet's filters, and says so when every row stays as it is. */
  const filter = async (id: 'data.clearFilter' | 'data.reapply') => {
    const found = await answer<{ shown: number; hidden: number }>(id)
    if (!found || found.shown || found.hidden) return
    const book = await answer<{ sheets: Array<{ name: string; hiddenRows: number[] }> }>('file.inspect')
    const hidden = book?.sheets.find((sheet) => sheet.name === state.sheet)?.hiddenRows.length
    say(id, t(!hidden ? 'filterNone' : id === 'data.reapply' ? 'filterSame' : 'filterNotCleared'))
  }

  const columns = () =>
    openAsk({
      title: title('data.textToColumns'),
      testId: 'sheet-text-to-columns',
      about: t('splitAbout'),
      fields: [
        cellsField('range', state.selection.split(',')[0]),
        { key: 'by', kind: 'choice', label: t('splitBy'), choices: ['comma', 'tab', 'semicolon', 'space', 'other'].map((by) => ({ value: by, label: t(`splitBy:${by}`) })) },
        { key: 'other', label: t('splitOther'), when: ({ by }) => by === 'other' },
      ],
      start: 'by',
      onOk: async ({ range, by, other }) => {
        const bad = badCells({ range }, [], ['range'])
        if (bad) return bad
        if (by === 'other' && [...other].length !== 1) return t('splitOneCharacter')
        const [[first, last]] = spansOf(range.slice(range.lastIndexOf('!') + 1), false)
        if (first !== last) return t('splitOneColumn')
        const split = { range, delimiters: [{ comma: ',', tab: '\t', semicolon: ';', space: ' ' }[by] ?? other] }
        const found = await answer<{ wouldReplace?: number }>('data.textToColumns', { ...split, overwrite: false })
        if (found?.wouldReplace) askConfirm({ title: title('data.textToColumns'), message: t('splitReplaces', { count: found.wouldReplace }), testId: 'sheet-split-confirm', onOk: () => void run('data.textToColumns', split).then(backToGrid) })
        return found != null
      },
    })

  /** A text file of the person's, read into a new sheet. */
  const fromFile = async (id: 'data.fromTextCsv' | 'data.getData', kinds: string[]) => {
    try {
      const path = await host.pick('import', kinds)
      if (!path) return
      const { bytes } = await host.files.read(path)
      let text: string
      try {
        text = new TextDecoder('utf-8', { fatal: true }).decode(bytes)
      } catch {
        // A file saved by an older Chinese spreadsheet.
        text = new TextDecoder('gb18030').decode(bytes)
      }
      const made = await answer<{ sheet?: string; rows?: number }>(id, { text })
      if (made?.sheet) say(id, t('imported', { sheet: made.sheet }))
    } catch (error) {
      toast('error', title(id), error instanceof Error ? error.message : String(error))
    }
  }

  const refresh = async () => {
    const found = await answer<{ refreshed: number }>('data.refreshAll', {})
    if (found) say('data.refreshAll', t(found.refreshed ? 'refreshed' : 'refreshedNone', { count: found.refreshed }))
  }

  /** A new scenario: its name and its cells, then the value each cell is to have in it. */
  const addScenario = (taken: string[]) =>
    openAsk({
      title: t('scenarioAddTitle'),
      testId: 'sheet-scenario-add',
      fields: [
        { key: 'name', label: t('scenarioName') },
        { key: 'changing', label: t('scenarioCells'), value: state.selection, hint: t('scenarioCellsHint') },
        { key: 'comment', label: t('nameComment'), hint: t('askOptional'), optional: true },
      ],
      onOk: async ({ name, changing, comment }) => {
        if (taken.some((other) => other.toLowerCase() === name.toLowerCase())) return t('scenarioTaken', { name })
        const none = listed(changing).find((place) => !isRange(place))
        if (none != null) return t('askNotRange', { text: none })
        const cells = cellsOf(changing, MAX_CHANGING)
        if (!cells?.length) return t('scenarioTooMany', { count: MAX_CHANGING })
        const fields = []
        for (const cell of cells) {
          const held = await answer<{ input: string; formula: string | null; value: Value }>('cell.get', { cell })
          if (!held) return false
          fields.push({ key: cell, label: cell, value: held.formula ? String(held.value ?? '') : held.input, optional: true })
        }
        openAsk({
          title: t('scenarioValuesTitle', { name }),
          testId: 'sheet-scenario-values',
          about: t('scenarioValuesAbout'),
          fields,
          start: cells[0],
          onOk: (values) => does('data.scenarioAdd', { name, changing: cells.join(','), values: cells.map((cell) => values[cell]), ...(comment ? { comment } : {}) }),
        })
        return true
      },
    })

  const summary = () =>
    openAsk({
      title: t('scenarioSummaryTitle'),
      testId: 'sheet-scenario-summary',
      about: t('scenarioSummaryAbout'),
      fields: [{ key: 'resultCells', label: t('scenarioResult'), value: state.content.startsWith('=') ? state.active : '', hint: t('scenarioCellsHint'), optional: true }],
      onOk: async ({ resultCells }) => {
        const none = listed(resultCells).find((place) => !isRange(place))
        if (none != null) return t('askNotRange', { text: none })
        return does('data.scenarioSummary', resultCells ? { resultCells: listed(resultCells).join(',') } : {})
      },
    })

  const scenarios = async () => {
    const found = (await answer<{ scenarios: Scenario[] }>('data.scenarioManager'))?.scenarios
    if (!found) return
    const named = (key: string) => found[Number(key)].name
    openAnswer({
      title: title('data.scenarioManager'),
      testId: 'sheet-scenarios',
      about: t('scenarioAbout'),
      rows: found.map((item, index) => {
        const cells = item.changing.split(',')
        const values = cells.map((cell, at) => `${cell} = ${item.values[at] ?? ''}`).join(t('listComma'))
        return { key: String(index), label: item.name, detail: item.comment ? `${values} · ${item.comment}` : values }
      }),
      none: t('scenarioNone'),
      actions: may('data.scenarioAdd')
        ? [
            ...(found.length ? [{ id: 'show', label: t('viewsShow'), run: (key: string) => run('data.scenarioShow', { name: named(key) }) }] : []),
            { id: 'add', label: t('scenarioAdd'), always: true, run: () => addScenario(found.map((item) => item.name)) },
            { id: 'summary', label: t('scenarioSummary'), run: summary },
            {
              id: 'delete',
              label: t('nameDelete'),
              stays: true,
              run: async (key) => {
                if (await does('data.scenarioDelete', { name: named(key) })) await scenarios()
              },
            },
          ]
        : [],
    })
  }

  const rules = async (chosen = 0, about = t('rulesAbout')) => {
    const on = { sheet: state.sheet }
    const list = async () => (await answer<{ rules: Array<{ ranges: string[]; rule: Rule }> }>('conditionalFormat.manageRules', on))?.rules
    const found = await list()
    if (!found) return
    /**
     * Changes the list, and shows it again with the rule moved by `by` chosen. Someone else may have changed it since
     * it was shown: the rule is looked for where it is now, and one that is not as shown any more is left alone.
     */
    const change = (what: 'moveUp' | 'moveDown' | 'delete', by = 0) => async (key: string) => {
      const now = await list()
      if (!now) return
      const at = stillAt(found, Number(key), now)
      if (at < 0) await rules(0, t('rulesChanged'))
      else if (await does('conditionalFormat.manageRules', { ...on, [what]: at })) await rules(Math.max(0, at + by))
    }
    openAnswer({
      title: title('conditionalFormat.manageRules'),
      testId: 'sheet-rules',
      about,
      rows: found.map(({ ranges, rule }, index) => ({ key: String(index), label: ruleText(rule, t), detail: t('rulesCells', { cells: ranges.join(t('listComma')) }) })),
      chosen: found.length ? String(Math.min(chosen, found.length - 1)) : undefined,
      none: t('rulesNone', { sheet: state.sheet }),
      actions: found.length
        ? [
            { id: 'select', label: t('rulesSelect'), run: (key) => run('select.set', { range: found[Number(key)].ranges.join(',') }) },
            { id: 'up', label: t('rulesUp'), stays: true, off: (key) => key === '0', run: change('moveUp', -1) },
            { id: 'down', label: t('rulesDown'), stays: true, off: (key) => Number(key) === found.length - 1, run: change('moveDown', 1) },
            { id: 'delete', label: t('nameDelete'), stays: true, run: change('delete') },
          ]
        : [],
    })
  }

  const errors = async () => {
    type Found = { errors: Array<{ sheet: string; cell: string; error: string; formula: string | null }>; circular: string[]; unlisted?: number }
    const found = await answer<Found>('formula.errorChecking')
    if (!found) return
    const here = placed(state.sheet, '')
    const rows = [
      ...found.errors.map((item) => ({ at: placed(item.sheet, item.cell), detail: item.formula ?? undefined, value: item.error })),
      // These show 0, not an error.
      ...found.circular.map((at) => ({ at, detail: t('errorsCircular'), value: undefined })),
    ]
    openAnswer({
      title: title('formula.errorChecking'),
      testId: 'sheet-errors',
      about: found.unlisted ? t('errorsSome', { count: found.errors.length, all: found.errors.length + found.unlisted }) : t('errorsAbout'),
      rows: rows.map(({ at, ...row }, index) => ({ key: String(index), label: at.startsWith(here) ? at.slice(here.length) : at, ...row })),
      none: t('errorsNone'),
      actions: rows.length ? [{ id: 'go', label: t('goToOk'), run: (key: string) => void goTo(rows[Number(key)].at) }] : [],
    })
  }

  return {
    'data.advancedFilter': advancedFilter,
    'data.consolidate': consolidate,
    'data.scenarioManager': scenarios,
    'data.removeDuplicates': () => duplicates('data.removeDuplicates'),
    'table.removeDuplicates': () => duplicates('table.removeDuplicates'),
    'data.clearFilter': () => filter('data.clearFilter'),
    'data.reapply': () => filter('data.reapply'),
    'data.textToColumns': columns,
    'data.fromTextCsv': () => fromFile('data.fromTextCsv', ['csv', 'tsv', 'txt']),
    'data.getData': () => fromFile('data.getData', ['csv', 'tsv', 'txt', 'json']),
    'data.refreshAll': refresh,
    'data.ungroup': async () => {
      // The engine greys these two where the selected rows are in no group.
      const grouped = enabled('data.showDetail') || enabled('data.hideDetail')
      if ((await run('data.ungroup', {})) != null && !grouped) say('data.ungroup', t('errorNoGroup'))
    },
    'conditionalFormat.manageRules': () => rules(),
    'formula.errorChecking': errors,
  }
}
