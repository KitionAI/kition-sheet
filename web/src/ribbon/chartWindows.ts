import { openAsk } from '../AskDialog'
import { placed, sameCells } from './answers'
import type { WindowTools } from './useRibbonWindows'

type Shown = { name: string; charts: Array<{ id: number; at: string; source: string | null; byRows: boolean | null }> }

/** Chart Design's Select Data, Change Colors and Move Chart, for the chart selected. */
export function chartWindows({ state, t, title, answer, does, cellsField, badCells }: WindowTools): Record<string, () => unknown> {
  const held = async () => {
    const book = await answer<{ sheets: Shown[] }>('file.inspect')
    const id = Number(/\d+$/.exec(state.chart ?? '')?.[0])
    return book?.sheets.find((sheet) => sheet.name === state.sheet)?.charts.find((chart) => chart.id === id)
  }
  return {
    'chart.selectData': async () => {
      const chart = await held()
      if (!chart) return
      openAsk({
        title: title('chart.selectData'),
        testId: 'sheet-chart-cells',
        about: t('chartCellsAbout'),
        fields: [cellsField('range', chart.source ?? '')],
        onOk: async ({ range }) => {
          const given = range.includes('!') ? range : placed(state.sheet, range)
          // The cells it shows already are no change, to its series neither.
          if (chart.source && sameCells(given, chart.source)) return true
          return badCells({ range }, [], ['range']) ?? does('chart.selectData', { range: given, ...(chart.byRows == null ? {} : { byRows: chart.byRows }) })
        },
      })
    },
    'chart.changeColors': () =>
      openAsk({
        title: title('chart.changeColors'),
        testId: 'sheet-chart-colours',
        fields: [{ key: 'palette', kind: 'choice', label: t('chartPalette'), choices: ['colorful', 'monochrome', ...[1, 2, 3, 4, 5, 6].map((n) => `accent${n}`)].map((value) => ({ value, label: value.startsWith('accent') ? t('chartPalette:accent', { n: value.slice(6) }) : t(`chartPalette:${value}`) })) }],
        onOk: ({ palette }) => does('chart.changeColors', { palette }),
      }),
    'chart.move': async () => {
      const chart = await held()
      if (!chart) return
      openAsk({
        title: title('chart.move'),
        testId: 'sheet-chart-move',
        fields: [{ key: 'sheet', kind: 'choice', label: t('chartMoveTo'), value: state.sheet, choices: state.sheets.map((sheet) => ({ value: sheet, label: sheet })) }, { ...cellsField('at', chart.at), label: t('chartMoveAt') }],
        onOk: async ({ sheet, at }, changed) => !changed.size || (badCells({ at }, ['at']) ?? does('chart.move', { sheet, at })),
      })
    },
  }
}

type Editor = WindowTools['editor']
type Series = { name: string; values: Array<number | null> }

/**
 * The editor's `run`, which asks what a pie or a doughnut made of a chart of several series shows: it has room for one. The
 * shared Change Chart Type hands on the first of them without a word.
 */
export function askingForSeries(run: Editor['run'], query: Editor['query'], t: WindowTools['t']): Editor['run'] {
  return async (id, params, options) => {
    const { ids, kind, series } = params ?? {}
    if (id !== 'drawing.chart' || (kind !== 'pie' && kind !== 'doughnut') || !Array.isArray(series)) return run(id, params, options)
    const described = await query<{ objects?: Array<{ chart?: { series: Series[] } }> }>('drawing.describe', { ids })
    const there = described?.objects?.[0]?.chart?.series ?? []
    if (there.length < 2) return run(id, params, options)
    openAsk({
      title: t('chartOneSeries'),
      testId: 'sheet-chart-series',
      about: t('chartOneSeriesAbout', { count: there.length }),
      fields: [{ key: 'series', kind: 'choice', label: t('chartOneSeriesField'), choices: there.map(({ name }, index) => ({ value: String(index), label: name || t('chartSeriesN', { n: index + 1 }) })) }],
      onOk: async ({ series: chosen }) => {
        const { name, values } = there[Number(chosen)]!
        return (await run(id, { ...params, series: [{ name, values }] }, options)) != null
      },
    })
    return null
  }
}
