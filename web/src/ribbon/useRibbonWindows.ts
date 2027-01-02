import { useEffect, useRef } from 'react'
import type { useKitEditorState } from '@kition/base/editor'
import { openAnswer, type AnswerRow } from '../AnswerDialog'
import { openAsk, type AskField } from '../AskDialog'
import { openInsertFunction } from '../InsertFunction'
import { tell } from '../SheetDialogs'
import { backToGrid, type SheetInfo } from '../sheet'
import { besides, isCell, isRange, placed, sizeOf } from './answers'

type Editor = ReturnType<typeof useKitEditorState>
type Values = Record<string, string>
type Name = { name: string; refersTo: string; scope: string; comment?: string }
/**
 * The ribbon buttons (menu rows, palette entries) whose command needs values, or answers something a person should
 * read: each opens a window of the editor in its place. Run with its values, by these windows or by an agent, a
 * command does what it did.
 */
function windows({ editor, state, t, phrase }: { editor: Editor; state: SheetInfo; t: (key: string, params?: Record<string, string | number>) => string; phrase: (text: string) => string }): Record<string, () => unknown> {
  const { run } = editor
  const title = (id: string) => phrase(editor.byId.get(id)?.title ?? '').replace(/…$/, '')
  /** Runs a command and reads its answer; one refused says why in a notice, and answers null. */
  const answer = async <T,>(id: string, params: Record<string, unknown> = {}): Promise<T | null> => {
    const text = await run(id, params)
    return text == null ? null : (JSON.parse(text) as T)
  }
  /** Runs what a window's OK does; false (the window stays) when it was refused, which a notice says. */
  const does = async (id: string, params: Record<string, unknown>) => (await run(id, params)) != null
  const goTo = (reference: string) => run('edit.goTo', { reference })
  const ids = state.shapes

  /** One number for the selected columns (or rows): their width (height), shown when they share it. */
  const lineSize = async (rows: boolean) => {
    type Sizes = { name: string; colWidths?: Record<string, number>; rowHeights?: Record<string, number>; defaultColumnWidth: number; defaultRowHeight: number }
    const sheet = (await answer<{ sheets: Sizes[] }>('file.inspect'))?.sheets.find((item) => item.name === state.sheet)
    const size = sheet ? sizeOf(state.selection, rows, (rows ? sheet.rowHeights : sheet.colWidths) ?? {}, rows ? sheet.defaultRowHeight : sheet.defaultColumnWidth) : null
    openAsk({
      title: phrase(rows ? 'Row Height' : 'Column Width'),
      testId: rows ? 'sheet-row-height' : 'sheet-column-width',
      fields: [{ key: 'size', kind: 'number', label: t(rows ? 'askRowHeight' : 'askColumnWidth'), value: size == null ? '' : String(size) }],
      onOk: async ({ size: given }) => {
        const points = Number(given)
        if (!Number.isFinite(points)) return t('askNumber')
        return rows ? does('row.setHeight', { height: points }) : does('column.setWidth', { width: points })
      },
    })
  }

  const defineName = () =>
    openAsk({
      title: title('name.define'),
      testId: 'sheet-define-name',
      fields: [
        { key: 'name', label: t('nameName') },
        { key: 'scope', label: t('nameScope'), kind: 'choice', choices: [{ value: 'Workbook', label: t('nameWorkbook') }, ...state.sheets.filter((sheet) => sheet !== 'Workbook').map((sheet) => ({ value: sheet, label: sheet }))] },
        { key: 'refersTo', label: t('nameRefersTo'), value: `=${placed(state.sheet, state.selection.includes(',') ? state.active : state.selection)}` },
        { key: 'comment', label: t('nameComment'), optional: true },
      ],
      onOk: ({ name, scope, refersTo, comment }) => does('name.define', { name, scope, refersTo, ...(comment ? { comment } : {}) }),
    })
  const nameRows = (names: Name[]): AnswerRow[] =>
    names.map((item, index) => ({ key: String(index), label: item.name, detail: `${item.refersTo} · ${item.scope === 'Workbook' ? t('nameWorkbook') : item.scope}${item.comment ? ` · ${item.comment}` : ''}` }))
  const align = async () => {
    const objects = await answer<Array<{ kind: string; id: number }>>('arrange.selectionPane')
    const kind = objects?.find((object) => ids.includes(String(object.id)))?.kind
    if (!kind) return
    const edges = ['left', 'center', 'right', 'top', 'middle', 'bottom']
    openAsk({
      title: title('arrange.align'),
      testId: 'sheet-align-objects',
      fields: [{ key: 'edge', label: t('alignObjects'), kind: 'choice', choices: edges.map((edge) => ({ value: edge, label: t(`alignObjects:${edge}`) })) }],
      onOk: ({ edge }) => does('arrange.align', { kind, ids: ids.map(Number), ...(['left', 'center', 'right'].includes(edge) ? { horizontal: edge } : { vertical: edge === 'middle' ? 'center' : edge }) }),
    })
  }

  const note = async () => {
    type Thread = { note?: boolean; anchor?: { label?: string }; comments?: Array<{ body?: string }> }
    const threads = (await answer<Thread[]>('comment.list')) ?? []
    const here = [placed(state.sheet, state.active), `'${state.sheet.replaceAll("'", "''")}'!${state.active}`, `${state.sheet}!${state.active}`]
    const held = threads.find((thread) => thread.note && here.includes(thread.anchor?.label ?? ''))
    openAsk({
      title: title('comment.addNote'),
      testId: 'sheet-note',
      about: t('noteAbout', { cell: state.active }),
      fields: [{ key: 'body', kind: 'text', label: t('noteText'), value: held?.comments?.[0]?.body ?? '' }],
      onOk: ({ body }) => does('comment.addNote', { body }),
    })
  }

  const several = state.selection.includes(':') && !state.selection.includes(',')
  const cellsField = (key: string, value = '', optional = false): AskField => ({ key, label: t(`ask:${key}`), value, optional, hint: t(key === 'range' ? 'askRangeHint' : 'askCellHint') })
  /** Why the fields' references cannot be used, if one is none. */
  const badCells = (values: Values, one: string[], many: string[] = []) => {
    const bad = [...one.filter((key) => values[key] && !isCell(values[key])), ...many.filter((key) => values[key] && !isRange(values[key]))][0]
    return bad ? t(many.includes(bad) ? 'askNotRange' : 'askNotCell', { text: values[bad] }) : null
  }

  return {
    'formula.useInFormula': async () => {
      const names = await answer<Name[]>('name.manage')
      if (!names) return
      openAnswer({
        title: title('formula.useInFormula'),
        testId: 'sheet-use-name',
        rows: nameRows(names),
        none: t('namesNone'),
        actions: names.length
          ? [{ id: 'insert', label: t('nameInsert'), run: (key) => run('formula.useInFormula', { name: names[Number(key)].name }) }]
          : [{ id: 'new', label: t('nameNew'), always: true, run: defineName }],
      })
    },
    'name.define': defineName,
    'comment.addNote': note,
    'arrange.align': align,
    'arrange.bringForward': () => run('drawing.arrange', { ids, order: 'forward' }),
    'arrange.sendBackward': () => run('drawing.arrange', { ids, order: 'backward' }),
    'arrange.rotate': () => run('drawing.transform', { ids, rotateBy: 90 }),
    'arrange.group': () => run('drawing.group', { ids }),
    'row.setHeight': () => lineSize(true),
    'column.setWidth': () => lineSize(false),
    'sparkline.insert': () =>
      openAsk({
        title: title('sparkline.insert'),
        testId: 'sheet-sparkline',
        fields: [
          cellsField('range', several ? state.selection : ''),
          cellsField('location', several ? besides(state.selection) : state.active),
          { key: 'kind', label: t('ask:kind'), kind: 'choice', choices: ['line', 'column', 'winLoss'].map((kind) => ({ value: kind, label: t(`sparkline:${kind}`) })) },
        ],
        onOk: async (values) => badCells(values, ['location'], ['range']) ?? does('sparkline.insert', values),
      }),
    'data.goalSeek': () =>
      openAsk({
        title: title('data.goalSeek'),
        testId: 'sheet-goal-seek',
        about: t('goalSeekAbout'),
        fields: [cellsField('set', state.content.startsWith('=') ? state.active : ''), { key: 'to', kind: 'number', label: t('ask:to') }, cellsField('changing')],
        onOk: async (values) => {
          const bad = badCells(values, ['set', 'changing'])
          if (bad) return bad
          const found = await answer<{ value: number; result: unknown; converged: boolean }>('data.goalSeek', values)
          if (!found) return false
          const shown = (value: unknown) => (typeof value === 'number' ? String(Number(value.toPrecision(12))) : String(value))
          tell(title('data.goalSeek'), t(found.converged ? 'goalSeekFound' : 'goalSeekNearest', { ...values, value: shown(found.value), result: shown(found.result) }), 'sheet-goal-seek-result')
          return true
        },
      }),
    'data.dataTable': () =>
      openAsk({
        title: title('data.dataTable'),
        testId: 'sheet-data-table',
        about: t('dataTableAbout'),
        fields: [cellsField('range', several ? state.selection : ''), cellsField('rowInput', '', true), cellsField('columnInput', '', true)],
        onOk: async (values) => {
          const bad = badCells(values, ['rowInput', 'columnInput'], ['range'])
          if (bad) return bad
          if (!values.rowInput && !values.columnInput) return t('dataTableInput')
          return does('data.dataTable', Object.fromEntries(Object.entries(values).filter(([, value]) => value)))
        },
      }),
  }
}

/** Puts the editor's windows in the place of the commands that need one (`windows`). */
export function useRibbonWindows(editor: Editor, state: SheetInfo | null, t: (key: string, params?: Record<string, string | number>) => string, phrase: (text: string) => string) {
  const latest = useRef({ editor, state, t, phrase })
  latest.current = { editor, state, t, phrase }
  const { opens } = editor
  const ready = state != null
  useEffect(() => {
    if (!ready) return undefined
    const now = () => latest.current.state && windows({ ...latest.current, state: latest.current.state })
    const closers = Object.keys(now() || {}).map((id) =>
      opens(id, () => {
        const held = now()
        if (held && latest.current.editor.enabled(id)) void held[id]?.()
      }),
    )
    return () => closers.forEach((close) => close())
  }, [opens, ready])
}
