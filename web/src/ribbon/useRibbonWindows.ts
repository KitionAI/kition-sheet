import { useEffect, useRef } from 'react'
import { toast, type useKitEditorState } from '@kition/base/editor'
import { openAnswer, type AnswerRow } from '../AnswerDialog'
import { openAsk, type AskField } from '../AskDialog'
import { openInsertFunction } from '../InsertFunction'
import { tell } from '../SheetDialogs'
import { backToGrid, type SheetInfo } from '../sheet'
import { chartWindows } from './chartWindows'
import { dataWindows } from './dataWindows'
import { editWindows } from './editWindows'
import { pageWindows } from './pageWindows'
import { absolute, besides, isCell, isRange, nameOn, namesOf, placed } from './answers'

/** The functions of each Function Library button, as Insert Function names their category. */
const FUNCTION_BUTTONS: Record<string, string> = {
  'formula.financial': 'financial',
  'formula.logical': 'logical',
  'formula.text': 'text',
  'formula.dateTime': 'dateTime',
  'formula.lookupReference': 'lookup',
  'formula.mathTrig': 'mathTrig',
  'formula.moreFunctions': 'statistical',
}
/** The most cells Circle Invalid Data selects, and names. */
const MAX_SELECTED = 200
const MAX_NAMED = 12

type Editor = ReturnType<typeof useKitEditorState>
type Values = Record<string, string>
type Translate = (key: string, params?: Record<string, string | number>) => string
/** What the windows of every tab are made with (dataWindows.ts, editWindows.ts). */
export type WindowTools = {
  editor: Editor
  state: SheetInfo
  t: Translate
  /** A command's name, as its button has it. */
  title: (id: string) => string
  /** Runs a command and reads its answer; one refused says why in a notice, and answers null. */
  answer: <T>(id: string, params?: Record<string, unknown>) => Promise<T | null>
  /** Runs what a window's OK does; false (the window stays) when it was refused, which a notice says. */
  does: (id: string, params: Record<string, unknown>) => Promise<boolean>
  /** Says in a notice what a command found or did, where the sheet does not show it. */
  say: (id: string, text: string) => void
  /** Whether this person may run a command at all: a window shows a viewer no button that would be refused. */
  may: (id: string) => boolean
  goTo: (reference: string) => unknown
  cellsField: (key: string, value?: string, optional?: boolean) => AskField
  /** Why the fields' references cannot be used, if one is none: `one` names a cell each, `many` cells. */
  badCells: (values: Values, one: string[], many?: string[]) => string | null
  /** The selection is one block of several cells. */
  several: boolean
}
type Name = { name: string; refersTo: string; scope: string; comment?: string }
type Suggestion = { index: number; rows: Field[]; columns: Field[]; values: Array<{ field: string; function: string }> }
type Field = string | { field: string; group?: string }
type Listed = { kind: string; id: number; at: string; title?: string | null; /** The group the shape is in. */ group?: number }

/**
 * The ribbon buttons (menu rows, palette entries) whose command needs values, or answers something a person should
 * read: each opens a window of the editor in its place. Run with its values, by these windows or by an agent, a
 * command does what it did.
 */
function windows({ editor, state, t, phrase }: { editor: Editor; state: SheetInfo; t: Translate; phrase: (text: string) => string }): Record<string, () => unknown> {
  const { run } = editor
  const title: WindowTools['title'] = (id) => phrase(editor.byId.get(id)?.title ?? '').replace(/…$/, '')
  const answer = async <T,>(id: string, params: Record<string, unknown> = {}): Promise<T | null> => {
    const text = await run(id, params)
    return text == null ? null : (JSON.parse(text) as T)
  }
  const does: WindowTools['does'] = async (id, params) => (await run(id, params)) != null
  const say: WindowTools['say'] = (id, text) => toast('info', title(id), text)
  const may = (id: string) => editor.host.readOnly !== true && editor.enabled(id)
  const goTo = (reference: string) => run('edit.goTo', { reference })
  const ids = state.shapes

  const insertFunction = (category: string, recent?: string[]) =>
    openInsertFunction({
      category,
      recent,
      onChoose: async (name) => {
        await run('formula.insertFunction', { name })
        backToGrid()
      },
      onCancel: backToGrid,
    })

  /** One number for the selected columns (or rows): their width (height), shown when they share it. */
  const lineSize = async (rows: boolean) => {
    const held = await answer<{ size: number | null }>('editor.lineSize', { rows })
    if (!held) return
    const { size } = held
    openAsk({
      title: phrase(rows ? 'Row Height' : 'Column Width'),
      testId: rows ? 'sheet-row-height' : 'sheet-column-width',
      fields: [{ key: 'size', kind: 'number', label: t(rows ? 'askRowHeight' : 'askColumnWidth'), value: size == null ? '' : String(size) }],
      onOk: async ({ size: given }, changed) => {
        // A row left at the height its text gives it goes on following its text.
        if (!changed.size) return true
        const points = Number(given)
        if (!Number.isFinite(points)) return t('askNumber')
        return rows ? does('row.setHeight', { height: points }) : does('column.setWidth', { width: points })
      },
    })
  }

  /** A new name. One there is already stays as it is: Name Manager changes it. */
  const defineName = async () => {
    const names = await answer<Name[]>('name.manage')
    if (!names) return
    openAsk({
      title: title('name.define'),
      testId: 'sheet-define-name',
      fields: [
        { key: 'name', label: t('nameName') },
        { key: 'scope', label: t('nameScope'), kind: 'choice', choices: [{ value: 'Workbook', label: t('nameWorkbook') }, ...state.sheets.filter((sheet) => sheet !== 'Workbook').map((sheet) => ({ value: sheet, label: sheet }))] },
        { key: 'refersTo', label: t('nameRefersTo'), value: `=${placed(state.sheet, absolute(state.selection.includes(',') ? state.active : state.selection))}` },
        { key: 'comment', label: t('nameComment'), hint: t('askOptional'), optional: true },
      ],
      onOk: async ({ name, scope, refersTo, comment }) => {
        const there = names.find((item) => item.scope === scope && item.name.toLowerCase() === name.toLowerCase())
        if (there) return t('nameTaken', { name: there.name, refersTo: there.refersTo })
        return does('name.define', { name, scope, refersTo, ...(comment ? { comment } : {}) })
      },
    })
  }
  /** What a name there is stands for, and its comment. */
  const changeName = ({ name, scope, refersTo, comment }: Name) =>
    openAsk({
      title: t('nameEditTitle', { name }),
      testId: 'sheet-edit-name',
      fields: [
        { key: 'refersTo', label: t('nameRefersTo'), value: refersTo },
        { key: 'comment', label: t('nameComment'), value: comment ?? '', hint: t('askOptional'), optional: true },
      ],
      onOk: (values) => does('name.define', { name, scope, ...values }),
    })
  const nameRows = (names: Name[]): AnswerRow[] =>
    names.map((item, index) => ({ key: String(index), label: item.name, detail: `${item.refersTo} · ${item.scope === 'Workbook' ? t('nameWorkbook') : item.scope}${item.comment ? ` · ${item.comment}` : ''}` }))
  const manageNames = async () => {
    const names = await answer<Name[]>('name.manage')
    if (!names) return
    openAnswer({
      title: title('name.manage'),
      testId: 'sheet-names',
      rows: nameRows(names),
      none: t('namesNone'),
      actions: [
        // The cells themselves: a name of another sheet, or one that this sheet has too, is not known here by itself.
        ...(names.length ? [{ id: 'go', label: t('goToOk'), run: (key: string) => goTo(isRange(names[Number(key)].refersTo.slice(1)) ? names[Number(key)].refersTo.slice(1) : nameOn(names[Number(key)], state.sheet)) }] : []),
        ...(may('name.define') ? [{ id: 'new', label: t('nameNew'), always: true, run: defineName }, { id: 'edit', label: t('nameEdit'), run: (key: string) => changeName(names[Number(key)]) }] : []),
        ...(may('name.delete')
          ? [
              {
                id: 'delete',
                label: t('nameDelete'),
                stays: true,
                run: async (key: string) => {
                  const { name, scope } = names[Number(key)]
                  if (await does('name.delete', { name, scope })) await manageNames()
                },
              },
            ]
          : []),
      ],
    })
  }

  const addView = (taken: string[]) =>
    openAsk({
      title: t('viewsAddTitle'),
      testId: 'sheet-view-add',
      fields: [{ key: 'save', label: t('viewsName') }],
      onOk: async ({ save }) => (taken.includes(save) ? t('viewsTaken', { name: save }) : does('view.customViews', { save })),
    })
  const customViews = async () => {
    const views = Object.keys((await answer<Record<string, unknown>>('view.customViews')) ?? {})
    openAnswer({
      title: title('view.customViews'),
      testId: 'sheet-views',
      about: t('viewsAbout'),
      rows: views.map((name) => ({ key: name, label: name })),
      none: t('viewsNone'),
      actions: [
        ...(views.length ? [{ id: 'show', label: t('viewsShow'), run: (show: string) => run('view.customViews', { show }) }] : []),
        ...(may('view.customViews')
          ? [
              { id: 'add', label: t('viewsAdd'), always: true, run: () => addView(views) },
              {
                id: 'delete',
                label: t('nameDelete'),
                stays: true,
                run: async (name: string) => {
                  if (await does('view.customViews', { delete: name })) await customViews()
                },
              },
            ]
          : []),
      ],
    })
  }

  /** The cells a formula reads, or whose formulas read a cell: a list to go to them from. */
  const trace = async (id: 'formula.tracePrecedents' | 'formula.traceDependents') => {
    const from = id === 'formula.tracePrecedents'
    const places = await answer<Array<{ sheet: string | null; range?: string; cell?: string }>>(id)
    if (!places) return
    const found = [...new Set(places.map((place) => placed(place.sheet, place.range ?? place.cell ?? '', state.sheet)))]
    openAnswer({
      title: title(id),
      testId: from ? 'sheet-precedents' : 'sheet-dependents',
      about: t(from ? 'traceReads' : 'traceReadBy', { cell: state.active }),
      rows: found.map((place) => ({ key: place, label: place })),
      none: t(from ? (state.content.startsWith('=') ? 'traceReadsNone' : 'traceNoFormula') : 'traceReadByNone', { cell: state.active }),
      actions: found.length ? [{ id: 'go', label: t('goToOk'), run: goTo }] : [],
    })
  }

  const align = async () => {
    const objects = await answer<Listed[]>('arrange.selectionPane')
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

  const objects = async () => {
    // The shapes of a group are selected with it, so the group stands for them.
    const listed = (await answer<Listed[]>('arrange.selectionPane'))?.filter((object) => object.group == null)
    if (!listed) return
    openAnswer({
      title: title('arrange.selectionPane'),
      testId: 'sheet-objects',
      // The object in front of the others comes first.
      rows: [...listed].reverse().map((object) => ({ key: String(object.id), label: object.title || t('objectName', { kind: t(`objectKind:${object.kind}`), id: object.id }), detail: t('objectAt', { cell: object.at }) })),
      none: t('objectsNone'),
      actions: listed.length
        ? [
            {
              id: 'select',
              label: t('objectSelect'),
              run: async (id) => {
                const object = listed.find((item) => String(item.id) === id)
                if (object && (await does('select.set', { range: object.at }))) await run('select.gridPoints', { id })
              },
            },
          ]
        : [],
    })
  }

  const suggestions = async () => {
    const found = await answer<{ source: string; suggestions: Suggestion[] }>('pivot.recommended')
    if (!found) return
    const field = (item: Field) => (typeof item !== 'string' && item.group === 'quarters' ? t('pivotQuarters', { field: item.field }) : t('pivotField', { field: typeof item === 'string' ? item : item.field }))
    const label = (item: Suggestion) => {
      const values = item.values.map((value) => t(`pivotOf:${value.function}`, { field: value.field })).join(t('listAnd'))
      const by = [...item.rows, ...item.columns].map(field).join(t('listAnd'))
      return by ? t('pivotBy', { values, by }) : values
    }
    const shown = found.source.replaceAll('$', '')
    openAnswer({
      title: title('pivot.recommended'),
      testId: 'sheet-pivot-suggestions',
      about: t('pivotSuggestAbout', { source: shown }),
      rows: found.suggestions.map((item) => ({ key: String(item.index), label: label(item) })),
      none: t('pivotSuggestNone', { source: shown }),
      actions: found.suggestions.length ? [{ id: 'insert', label: t('pivotSuggestInsert'), run: (index) => run('pivot.recommended', { source: found.source, apply: Number(index) }) }] : [],
    })
  }

  const statistics = async () => {
    type Counts = Record<string, number | string>
    const found = await answer<{ sheet: Counts; workbook: Counts }>('workbook.statistics')
    if (!found) return
    const rows = (group: 'sheet' | 'workbook', keys: string[]) => keys.map((key) => ({ key: `${group}-${key}`, label: t(`count:${key}`), value: String(found[group][key] ?? 0), group }))
    openAnswer({
      title: title('workbook.statistics'),
      testId: 'sheet-statistics',
      groups: [
        { key: 'sheet', label: t('countSheet', { sheet: state.sheet }) },
        { key: 'workbook', label: t('nameWorkbook') },
      ],
      rows: [...rows('sheet', ['endOfSheet', 'cellsWithData', 'formulas', 'tables', 'charts', 'commentCount']), ...rows('workbook', ['sheets', 'cellsWithData', 'tables', 'charts', 'names'])],
      none: '',
    })
  }

  const accessibility = async () => {
    const issues = await answer<Array<{ sheet: string; issue: string; object?: string; count?: number }>>('accessibility.check')
    if (!issues) return
    openAnswer({
      title: title('accessibility.check'),
      testId: 'sheet-accessibility',
      about: t('accessibleAbout'),
      rows: issues.map((item, index) => ({ key: String(index), label: t(`accessible:${item.issue}`, { count: item.count ?? 0 }), detail: t('countSheet', { sheet: item.sheet }) })),
      none: t('accessibleNone'),
      actions: issues.length ? [{ id: 'go', label: t('accessibleShow'), run: (key) => run('sheet.activate', { sheet: issues[Number(key)].sheet }) }] : [],
    })
  }

  const circleInvalid = async () => {
    const found = await answer<{ invalid: string[]; unchecked?: number }>('data.circleInvalid')
    if (!found) return
    const invalid = [...new Set(found.invalid)]
    const rest = found.unchecked ? t('invalidUnchecked', { count: found.unchecked }) : ''
    const say = (text: string) => tell(title('data.circleInvalid'), [text, rest].filter(Boolean).join(' '), 'sheet-invalid')
    if (!invalid.length) return say(t(rest ? 'invalidNoneChecked' : 'invalidNone', { sheet: state.sheet }))
    if (!(await does('select.set', { range: invalid.slice(0, MAX_SELECTED).join(',') }))) return
    const cells = `${invalid.slice(0, MAX_NAMED).join(t('listComma'))}${invalid.length > MAX_NAMED ? '…' : ''}`
    say(t(invalid.length > MAX_SELECTED ? 'invalidMany' : 'invalidFound', { count: invalid.length, selected: MAX_SELECTED, cells }))
  }

  /** Names from the labels beside the selected cells, or that there are none. */
  const namesFromLabels = async () => {
    const made = await answer<{ created: number; skipped: unknown[] }>('name.addFromSelection', {})
    if (made) say('name.addFromSelection', made.created ? t('namesMade', { count: made.created }) : t(made.skipped.length ? 'namesThere' : 'namesNoLabels'))
  }

  /** When formulas are calculated: by themselves, or when the person asks. */
  const calculation = async () => {
    const book = await answer<{ calcMode: string }>('file.inspect')
    if (!book) return
    openAsk({
      title: title('formula.calculationOptions'),
      testId: 'sheet-calculation',
      fields: [
        {
          key: 'mode',
          kind: 'choice',
          label: t('calculation'),
          value: `${book.calcMode[0].toLowerCase()}${book.calcMode.slice(1)}`,
          choices: ['automatic', 'automaticExceptTables', 'manual'].map((mode) => ({ value: mode, label: t(`calculation:${mode}`) })),
        },
      ],
      onOk: ({ mode }, changed) => !changed.size || does('formula.calculationOptions', { mode }),
    })
  }

  /** What only a printed page, the file or a refusal shows, turned on or off. */
  const turn = async (id: string, key: string) => {
    const now = await answer<Record<string, boolean>>(id, {})
    if (now) say(id, t(`${key}:${now[key] ? 'on' : 'off'}`))
  }

  /** Protect Sheet and Unprotect Sheet: what shows otherwise is a lock on the sheet's tab. */
  const protect = async (id: 'sheet.protect' | 'sheet.unprotect') => {
    const was = state.tabs.find((tab) => tab.name === state.sheet)?.protected
    if (id === 'sheet.unprotect' && !was) say(id, t('sheetNotProtected', { sheet: state.sheet }))
    // Once more, it would be protected without its password and with nothing allowed.
    else if (id === 'sheet.protect' && was) say(id, t('sheetProtectedAlready', { sheet: state.sheet }))
    else if (await does(id, {})) say(id, t(id === 'sheet.protect' ? 'sheetProtected' : 'sheetUnprotected', { sheet: state.sheet }))
  }

  const deleteThreads = async () => {
    const count = async () => (await answer<unknown[]>('comment.list'))?.length
    const was = await count()
    if ((await does('comment.delete', {})) && was != null && (await count()) === was) say('comment.delete', t('threadsNone'))
  }

  const note = async () => {
    type Thread = { id: string; note?: boolean; anchor?: { label?: string }; comments?: Array<{ body?: string }> }
    const threads = await answer<Thread[]>('comment.list')
    // Not known whether the cell has a note: a new one would take its place.
    if (!threads) return
    const here = namesOf(state.sheet, state.active)
    const held = threads.find((thread) => thread.note && here.includes(thread.anchor?.label ?? ''))
    openAsk({
      title: held ? t('noteEditTitle') : title('comment.addNote'),
      testId: 'sheet-note',
      about: t('noteAbout', { cell: state.active }),
      fields: [{ key: 'body', kind: 'text', label: t('noteText'), value: held?.comments?.[0]?.body ?? '' }],
      // A note there is keeps who wrote it and whether it shows by itself.
      onOk: ({ body }) => (held ? does('comment.edit', { id: held.id, body }) : does('comment.addNote', { body })),
    })
  }

  const several = state.selection.includes(':') && !state.selection.includes(',')
  const cellsField: WindowTools['cellsField'] = (key, value = '', optional = false) => ({ key, label: t(`ask:${key}`), value, optional, hint: t(key === 'range' ? 'askRangeHint' : 'askCellHint') })
  const badCells: WindowTools['badCells'] = (values, one, many = []) => {
    const bad = [...one.filter((key) => values[key] && !isCell(values[key])), ...many.filter((key) => values[key] && !isRange(values[key]))][0]
    return bad ? t(many.includes(bad) ? 'askNotRange' : 'askNotCell', { text: values[bad] }) : null
  }
  const tools: WindowTools = { editor, state, t, title, answer, does, say, may, goTo, cellsField, badCells, several }

  return {
    ...chartWindows(tools),
    ...dataWindows(tools),
    ...editWindows(tools),
    ...pageWindows(tools),
    ...Object.fromEntries(Object.entries(FUNCTION_BUTTONS).map(([id, category]) => [id, () => insertFunction(category)])),
    'formula.recentlyUsed': async () => insertFunction('recent', (await answer<string[]>('formula.recentlyUsed')) ?? []),
    'formula.useInFormula': async () => {
      const names = await answer<Name[]>('name.manage')
      if (!names) return
      openAnswer({
        title: title('formula.useInFormula'),
        testId: 'sheet-use-name',
        rows: nameRows(names),
        none: t('namesNone'),
        actions: names.length
          ? [{ id: 'insert', label: t('nameInsert'), run: (key) => run('formula.useInFormula', { name: nameOn(names[Number(key)], state.sheet) }) }]
          : may('name.define')
            ? [{ id: 'new', label: t('nameNew'), always: true, run: defineName }]
            : [],
      })
    },
    'name.manage': manageNames,
    'name.addFromSelection': namesFromLabels,
    'formula.calculationOptions': calculation,
    'page.printGridlines': () => turn('page.printGridlines', 'gridlines'),
    'page.printHeadings': () => turn('page.printHeadings', 'headings'),
    'name.define': defineName,
    'formula.tracePrecedents': () => trace('formula.tracePrecedents'),
    'formula.traceDependents': () => trace('formula.traceDependents'),
    'workbook.statistics': statistics,
    'accessibility.check': accessibility,
    'comment.addNote': note,
    'comment.delete': deleteThreads,
    'sheet.protect': () => protect('sheet.protect'),
    'sheet.unprotect': () => protect('sheet.unprotect'),
    'workbook.protect': () => turn('workbook.protect', 'protectedStructure'),
    'view.customViews': customViews,
    'pivot.recommended': suggestions,
    'data.circleInvalid': circleInvalid,
    'arrange.selectionPane': objects,
    'arrange.align': align,
    // The engine does these to the objects selected, and greys them for those it cannot do them to.
    ...Object.fromEntries(['arrange.bringForward', 'arrange.sendBackward', 'arrange.rotate', 'arrange.group'].map((id) => [id, () => run(id, {})])),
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
export function useRibbonWindows(editor: Editor, state: SheetInfo | null, t: Translate, phrase: (text: string) => string) {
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
