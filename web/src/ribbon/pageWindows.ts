import { openAsk, type AskField } from '../AskDialog'
import type { WindowTools } from './useRibbonWindows'

type Lines = { first: string | number; last: string | number } | null
type Setup = {
  orientation: string
  paper: string
  margins: Record<(typeof SIDES)[number], number>
  scale: number
  fitTo?: { width: number; height: number } | null
  centerHorizontally: boolean
  centerVertically: boolean
  header: string
  footer: string
  printArea?: string
  titleRows?: Lines
  titleColumns?: Lines
  rowBreaks: number[]
  columnBreaks: string[]
}
const SIDES = ['top', 'bottom', 'left', 'right'] as const
const PAPERS = ['a4', 'a3', 'a5', 'b4', 'b5', 'letter', 'legal', 'tabloid', 'ledger', 'executive']
/** The margins Normal, Wide and Narrow stand for: top, bottom, left and right, in points. */
const MARGINS: Record<string, number[]> = { normal: [54, 54, 50.4, 50.4], wide: [72, 72, 72, 72], narrow: [54, 54, 18, 18] }
/** Pages wide and tall (0: as many as it takes). */
const FITS: Record<string, { width: number; height: number }> = { columns: { width: 1, height: 0 }, rows: { width: 0, height: 1 }, page: { width: 1, height: 1 } }
/** What a header or a footer can say, and its codes in the file. */
const LINES: Record<string, string> = { none: '', page: '&C&P', pages: '&C&P / &N', sheet: '&C&A', file: '&C&F', date: '&R&D' }
/** The pages a sheet is fitted to, at most, wide and tall (the file's limit). */
const MAX_PAGES = 32_767
/** Points in a centimetre. */
const CM = 72 / 2.54

/** Page Layout's Page Setup and Scale to Fit, and Insert's Header & Footer: windows with what the sheet has now. */
export function pageWindows({ state, t, title, answer, does, cellsField, badCells, editor: { run } }: WindowTools): Record<string, () => unknown> {
  const held = () => answer<Setup>('page.pageSetup', {})
  const choice = (key: string, choices: string[], value: string): AskField => ({ key, kind: 'choice', label: t(`page:${key}`), value, choices: choices.map((one) => ({ value: one, label: t(`page:${key}:${one}`) })) })

  /** A window of some of the page's settings. Each of `parts` is one button's. */
  const setup = (id: string, ...parts: Array<'orientation' | 'paper' | 'margins' | 'scale' | 'center'>) => async () => {
    const now = await held()
    if (!now) return
    const preset = Object.keys(MARGINS).find((name) => SIDES.every((side, index) => Math.abs(now.margins[side] - MARGINS[name][index]) < 0.1)) ?? 'own'
    const fit = now.fitTo ? (Object.keys(FITS).find((name) => FITS[name].width === now.fitTo?.width && FITS[name].height === now.fitTo?.height) ?? 'pages') : 'percent'
    const fields: Record<(typeof parts)[number], AskField[]> = {
      orientation: [choice('orientation', ['portrait', 'landscape'], now.orientation)],
      paper: [{ key: 'paper', kind: 'choice', label: t('page:paper'), value: now.paper, choices: [...new Set([...PAPERS, now.paper])].map((paper) => ({ value: paper, label: PAPERS.includes(paper) ? t(`page:paper:${paper}`) : paper })) }],
      margins: [
        choice('margins', [...Object.keys(MARGINS), 'own'], preset),
        ...SIDES.map((side): AskField => ({ key: side, kind: 'number', label: t(`page:margins:${side}`), value: String(Number((now.margins[side] / CM).toFixed(2))), when: ({ margins }) => margins === 'own' })),
      ],
      scale: [
        choice('fit', ['percent', ...Object.keys(FITS), 'pages'], fit),
        { key: 'percent', kind: 'number', label: t('page:percent'), value: String(Math.round(now.scale * 100)), when: (values) => values.fit === 'percent' },
        ...(['width', 'height'] as const).map((key): AskField => ({ key, kind: 'number', label: t(`page:${key}`), value: String(now.fitTo?.[key] ?? 1), when: (values) => values.fit === 'pages' })),
      ],
      center: (['centerHorizontally', 'centerVertically'] as const).map((key): AskField => ({ key, kind: 'check', label: t(`page:${key}`), value: now[key] ? 'true' : '' })),
    }
    openAsk({
      title: title(id),
      testId: 'sheet-page-setup',
      about: t('pageAbout', { sheet: state.sheet }),
      fields: parts.flatMap((part) => fields[part]),
      onOk: async (values, changed) => {
        // What the person left as it was is not sent: a margin shown in centimetres is not its own width again.
        const number = (key: string, least: number, most: number) => (values[key] && Number(values[key]) >= least && Number(values[key]) <= most ? Number(values[key]) : null)
        const given: Record<string, unknown> = {}
        if (changed.has('orientation')) given.orientation = values.orientation
        if (changed.has('paper')) given.paper = values.paper
        if (values.margins === 'own') {
          const sides = SIDES.filter((side) => changed.has(side))
          if (sides.some((side) => number(side, 0, 50) == null)) return t('pageMarginRange')
          if (sides.length) given.margins = Object.fromEntries(sides.map((side) => [side, Number(values[side]) * CM]))
        } else if (changed.has('margins')) given.margins = Object.fromEntries(SIDES.map((side, index) => [side, MARGINS[values.margins][index]]))
        if (['fit', 'percent', 'width', 'height'].some((key) => changed.has(key))) {
          if (values.fit === 'percent') {
            const percent = number('percent', 10, 400)
            if (percent == null) return t('pagePercentRange')
            given.scale = changed.has('percent') ? percent / 100 : now.scale
          } else if (values.fit === 'pages') {
            const [width, height] = [number('width', 0, MAX_PAGES), number('height', 0, MAX_PAGES)]
            if (width == null || height == null || !Number.isInteger(width) || !Number.isInteger(height)) return t('pagePagesRange', { most: MAX_PAGES })
            given.fitTo = { width, height }
          } else given.fitTo = FITS[values.fit]
        }
        for (const key of ['centerHorizontally', 'centerVertically']) if (changed.has(key)) given[key] = values[key] === 'true'
        return !Object.keys(given).length || does('page.pageSetup', given)
      },
    })
  }

  const area = async () => {
    const now = await held()
    if (!now) return
    openAsk({
      title: title('page.printArea'),
      testId: 'sheet-print-area',
      about: now.printArea ? t('printAreaNow', { range: now.printArea }) : t('printAreaNone'),
      fields: [cellsField('range', state.selection.split(',')[0])],
      onOk: async ({ range }) => badCells({ range }, [], ['range']) ?? does('page.printArea', { range }),
      also: now.printArea ? { id: 'clear', label: t('printAreaClear'), run: () => run('page.printArea', { clear: true }) } : undefined,
    })
  }

  const titles = async () => {
    const now = await held()
    if (!now) return
    const shown = (lines?: Lines) => (lines ? `${lines.first}:${lines.last}` : '')
    openAsk({
      title: title('page.printTitles'),
      testId: 'sheet-print-titles',
      about: t('printTitlesAbout'),
      fields: [
        { key: 'rows', label: t('printTitlesRows'), value: shown(now.titleRows), hint: t('printTitlesRowsHint'), optional: true },
        { key: 'cols', label: t('printTitlesColumns'), value: shown(now.titleColumns), hint: t('printTitlesColumnsHint'), optional: true },
      ],
      onOk: async (values, changed) => {
        if (!changed.size) return true
        const given: Record<string, string> = {}
        for (const [key, one, hint] of [['rows', /^[1-9]\d*(:[1-9]\d*)?$/, 'printTitlesRowsHint'], ['cols', /^[a-z]{1,3}(:[a-z]{1,3})?$/i, 'printTitlesColumnsHint']] as const) {
          const text = values[key].replaceAll('$', '')
          if (text && !one.test(text)) return t('printTitlesBad', { text, example: t(hint) })
          if (text) given[key] = text.includes(':') ? text : `${text}:${text}`
        }
        return does('page.printTitles', given)
      },
    })
  }

  const breaks = async () => {
    const now = await held()
    if (!now) return
    const [column, row] = [state.active.replace(/\d+/, ''), Number(state.active.replace(/\D+/, ''))]
    const here = now.rowBreaks.includes(row) || now.columnBreaks.includes(column)
    const there = [...now.rowBreaks.map((at) => t('breaksRow', { row: at })), ...now.columnBreaks.map((at) => t('breaksColumn', { column: at }))]
    openAsk({
      title: title('page.breaks'),
      testId: 'sheet-page-breaks',
      about: `${t('breaksAbout', { cell: state.active })} ${there.length ? t('breaksNow', { places: there.join(t('listComma')) }) : t('breaksNone')}`,
      fields: [choice('breaks', ['insert', ...(here ? ['remove'] : []), ...(there.length ? ['reset'] : [])], here ? 'remove' : 'insert')],
      onOk: async ({ breaks: act }) => (act === 'insert' && state.active === 'A1' ? t('breaksFirst') : does('page.breaks', { cell: state.active, [act]: true })),
    })
  }

  const lines = async () => {
    const now = await held()
    if (!now) return
    const kind = (codes: string) => Object.keys(LINES).find((name) => LINES[name] === codes) ?? 'own'
    const own = (key: 'header' | 'footer'): AskField[] => [
      { ...choice('line', [...Object.keys(LINES), 'own'], kind(now[key])), key, label: t(`page:${key}`) },
      // A text by itself is centred; its codes (&L, &P) stay as the file has them.
      { key: `${key}Text`, label: t('page:text'), value: kind(now[key]) === 'own' ? now[key].replace(/^&C(?=[^&]*$)/, '') : '', hint: t('pageTextHint'), when: (values) => values[key] === 'own' },
    ]
    openAsk({
      title: title('page.headerFooter'),
      testId: 'sheet-header-footer',
      about: t('headerFooterAbout'),
      fields: [...own('header'), ...own('footer')],
      onOk: (values, changed) => {
        const codes = (key: 'header' | 'footer') => (values[key] === 'own' ? `${values[`${key}Text`].includes('&') ? '' : '&C'}${values[`${key}Text`]}` : LINES[values[key]])
        const lines = (['header', 'footer'] as const).filter((key) => changed.has(key) || changed.has(`${key}Text`))
        return !lines.length || does('page.headerFooter', Object.fromEntries(lines.map((key) => [key, codes(key)])))
      },
    })
  }

  return {
    'page.pageSetup': setup('page.pageSetup', 'orientation', 'paper', 'margins', 'scale', 'center'),
    'page.orientation': setup('page.orientation', 'orientation'),
    'page.size': setup('page.size', 'paper'),
    'page.margins': setup('page.margins', 'margins'),
    'page.scaleToFit': setup('page.scaleToFit', 'scale'),
    'page.printArea': area,
    'page.printTitles': titles,
    'page.breaks': breaks,
    'page.headerFooter': lines,
  }
}
