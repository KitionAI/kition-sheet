import { openAsk } from '../AskDialog'
import type { WindowTools } from './useRibbonWindows'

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
