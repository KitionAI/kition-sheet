import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import { Button, Checkbox, MenuItem, Modal, ModalBody, ModalContent, ModalFooter, ModalHeader, ModalTitle, Select, TextInput, useKitEditor } from '@kition/base/editor'
import { ChevronDownIcon as ChevronDown } from '@kition/tessera/icons/react'
import { RadioGroup } from '@kition/tessera/ui'
import { toScreen, type Pins } from './commentAnchors'
import type { ViewStore } from './CommentMarks'
import { chosen, found, keyOf, tickedAsRead, toldApart, type FilterValues } from './filterChoices'
import { isSaveKey } from './focus'
import { backToGrid } from './sheet'

/** A filter button pressed (`dialog` `filterMenu`): its header cell and the button's rectangle (document pixels). */
export type FilterAsk = { cell: string; rect: [number, number, number, number]; cellRect: [number, number, number, number] }

/** What `data.filterValues` answers for the column. */
type FilterColumn = FilterValues & {
  range: string
  table: string | null
  column: string
  header: string
  kind: 'text' | 'number' | 'date'
  criterion: { kind: string; operator?: string; value?: string; secondOperator?: string; secondValue?: string; and?: boolean; period?: string } | null
}

/** A comparison of the text, number or date conditions (`data.filterBy`'s `custom` operators). */
type Condition = { key: string; operator: string; secondOperator?: string }
const TEXT_CONDITIONS: Condition[] = [
  { key: 'filterEquals', operator: '=' },
  { key: 'filterNotEquals', operator: '<>' },
  { key: 'filterBeginsWith', operator: 'beginsWith' },
  { key: 'filterEndsWith', operator: 'endsWith' },
  { key: 'filterContains', operator: 'contains' },
  { key: 'filterNotContains', operator: 'notContains' },
]
const NUMBER_CONDITIONS: Condition[] = [
  { key: 'filterEquals', operator: '=' },
  { key: 'filterNotEquals', operator: '<>' },
  { key: 'filterGreater', operator: '>' },
  { key: 'filterGreaterOrEqual', operator: '>=' },
  { key: 'filterLess', operator: '<' },
  { key: 'filterLessOrEqual', operator: '<=' },
  { key: 'filterBetween', operator: '>=', secondOperator: '<=' },
]
const OPERATORS = ['=', '<>', '>', '>=', '<', '<=', 'beginsWith', 'endsWith', 'contains', 'notContains']
const OPERATOR_KEYS: Record<string, string> = {
  '=': 'filterEquals',
  '<>': 'filterNotEquals',
  '>': 'filterGreater',
  '>=': 'filterGreaterOrEqual',
  '<': 'filterLess',
  '<=': 'filterLessOrEqual',
  beginsWith: 'filterBeginsWith',
  endsWith: 'filterEndsWith',
  contains: 'filterContains',
  notContains: 'filterNotContains',
}

/** The periods counted from today (`data.filterBy`'s `timePeriod`), then the ones of any year. */
const PERIODS_FROM_TODAY = [
  ...['yesterday', 'today', 'tomorrow', 'lastWeek', 'thisWeek', 'nextWeek', 'lastMonth', 'thisMonth', 'nextMonth'],
  ...['lastQuarter', 'thisQuarter', 'nextQuarter', 'lastYear', 'thisYear', 'nextYear', 'yearToDate'],
]
const PERIODS_ANY_YEAR = [
  ...['quarter1', 'quarter2', 'quarter3', 'quarter4', 'january', 'february', 'march', 'april', 'may', 'june'],
  ...['july', 'august', 'september', 'october', 'november', 'december'],
]

let asked: FilterAsk | null = null
const listeners = new Set<(ask: FilterAsk | null) => void>()
/** Opens a filter button's list (or closes it with `null`). */
export const openFilterMenu = (ask: FilterAsk | null) => {
  asked = ask
  for (const listener of listeners) listener(ask)
}

type Custom = { operator: string; value: string; secondOperator: string; secondValue: string; and: boolean }
type Top = { bottom: boolean; count: string; percent: boolean }

/**
 * A filter button's list, shown under the button: sort the filter's rows by the column
 * (升序, 降序), tick the values to show (with a search box, 全选 and the blanks), or pick a text,
 * number or date condition (a dialog for its value; 前十项; above or below the average; the dates
 * of a period such as this month); 清空条件 shows every row again. The sheet's AutoFilter and a table's header buttons alike.
 */
export function FilterMenu({ views, pins }: { views: ViewStore; pins: Pins }) {
  const { run, t } = useKitEditor()
  const view = useSyncExternalStore(views.subscribe, views.get)
  const [ask, setAsk] = useState<FilterAsk | null>(asked)
  const [column, setColumn] = useState<FilterColumn | null>(null)
  const [checked, setChecked] = useState<Set<string>>(new Set())
  const [blanks, setBlanks] = useState(true)
  const [search, setSearch] = useState('')
  const [conditions, setConditions] = useState(false)
  const [custom, setCustom] = useState<Custom | null>(null)
  const [top, setTop] = useState<Top | null>(null)
  const [period, setPeriod] = useState<string | null>(null)
  const panel = useRef<HTMLDivElement>(null)

  useEffect(() => {
    listeners.add(setAsk)
    return () => {
      listeners.delete(setAsk)
    }
  }, [])
  // The column's values, each time a button opens the list.
  useEffect(() => {
    setColumn(null)
    setSearch('')
    setConditions(false)
    if (!ask) return
    let live = true
    void run('data.filterValues', { cell: ask.cell }).then((raw) => {
      if (!live || !raw) return
      const answer = JSON.parse(raw) as FilterColumn
      setColumn(answer)
      setChecked(tickedAsRead(answer))
      setBlanks(answer.blanks?.checked ?? true)
    })
    return () => {
      live = false
    }
  }, [ask, run])
  // A press outside the list, or Escape, closes it.
  useEffect(() => {
    if (!ask || custom || top || period) return
    const away = (event: PointerEvent) => {
      if (panel.current && event.target instanceof Node && !panel.current.contains(event.target)) close()
    }
    const key = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation()
        close()
      }
    }
    window.addEventListener('pointerdown', away, true)
    window.addEventListener('keydown', key, true)
    return () => {
      window.removeEventListener('pointerdown', away, true)
      window.removeEventListener('keydown', key, true)
    }
  })

  const shown = useMemo(() => (column ? found(column, search) : []), [column, search])

  function close() {
    openFilterMenu(null)
    backToGrid()
  }
  const filterBy = async (params: Record<string, unknown>) => {
    if (!ask) return
    close()
    await run('data.filterBy', { cell: ask.cell, ...params })
  }
  const sort = async (order: 'asc' | 'desc') => {
    if (!column) return
    close()
    await run('data.sort', { range: column.range, header: true, keys: [{ column: column.column, order }] })
  }
  const apply = () => {
    if (!column) return
    const params = chosen(column, checked, blanks, search)
    if (params) void filterBy(params)
    else close()
  }

  if (!ask || !view) return null
  const at = toScreen(view, pins, ask.cellRect[0], ask.cellRect[3])
  const allShown = shown.length > 0 && shown.every((value) => checked.has(keyOf(value))) && (search.trim() !== '' || column?.blanks == null || blanks)
  const toggleAll = () => {
    const next = new Set(checked)
    for (const value of shown) {
      if (allShown) next.delete(keyOf(value))
      else next.add(keyOf(value))
    }
    setChecked(next)
    if (!search.trim()) setBlanks(!allShown)
  }
  const kindLabel = column?.kind === 'number' ? t('filterNumber') : column?.kind === 'date' ? t('filterDate') : t('filterText')
  const active = column?.criterion?.kind === 'timePeriod' ? column.criterion.period : undefined
  const choices = column?.kind === 'text' ? TEXT_CONDITIONS : NUMBER_CONDITIONS
  const label = (value: string) => (value === '' ? t('filterEmptyText') : value)
  return (
    <>
      <div
        ref={panel}
        className="sheet-filter-menu"
        style={{ left: Math.max(0, at.x), top: at.y + 1 }}
        role="dialog"
        aria-label={t('filterTitle')}
        data-testid="sheet-filter-menu"
        onPointerDown={(event) => event.stopPropagation()}
        onKeyDown={(event) => {
          if (event.key === 'Enter' && !(event.target instanceof HTMLButtonElement)) apply()
          event.stopPropagation()
        }}
      >
        <div className="sheet-filter-sort">
          <Button variant="secondary" onClick={() => void sort('asc')} data-testid="sheet-filter-asc">
            {t('filterAscending')}
          </Button>
          <Button variant="secondary" onClick={() => void sort('desc')} data-testid="sheet-filter-desc">
            {t('filterDescending')}
          </Button>
        </div>
        <div className="sheet-filter-tabs">
          <span className="sheet-filter-tab" aria-current="true">
            {t('filterContent')}
          </span>
          <Button variant="ghost" className="sheet-filter-tab" aria-expanded={conditions} onClick={() => setConditions(!conditions)} data-testid="sheet-filter-conditions">
            {active ? t(`period:${active}`) : kindLabel}
            <ChevronDown size={12} aria-hidden="true" />
          </Button>
        </div>
        {conditions ? (
          <div className="sheet-filter-conditions" role="menu" data-testid="sheet-filter-condition-list">
            {choices.map((choice) => (
              <MenuItem
                key={choice.key}
                label={`${t(choice.key)}…`}
                onSelect={() => {
                  setConditions(false)
                  setCustom({ operator: choice.operator, value: '', secondOperator: choice.secondOperator ?? '=', secondValue: '', and: true })
                }}
                testId={`sheet-filter-cond-${choice.key}`}
              />
            ))}
            {column?.kind === 'date' ? (
              <MenuItem label={`${t('filterPeriod')}…`} onSelect={() => setPeriod(active ?? 'thisMonth')} testId="sheet-filter-cond-period" />
            ) : null}
            {column?.kind !== 'text' ? (
              <>
                <MenuItem label={`${t('filterTop')}…`} onSelect={() => setTop({ bottom: false, count: '10', percent: false })} testId="sheet-filter-cond-top" />
                <MenuItem label={t('filterAboveAverage')} onSelect={() => void filterBy({ aboveAverage: true })} testId="sheet-filter-cond-above" />
                <MenuItem label={t('filterBelowAverage')} onSelect={() => void filterBy({ aboveAverage: false })} testId="sheet-filter-cond-below" />
              </>
            ) : null}
            <MenuItem label={`${t('filterCustom')}…`} onSelect={() => setCustom({ operator: '=', value: '', secondOperator: '=', secondValue: '', and: true })} testId="sheet-filter-cond-custom" />
          </div>
        ) : null}
        <TextInput
          type="search"
          value={search}
          placeholder={t('filterSearch')}
          onChange={(event) => setSearch(event.target.value)}
          data-testid="sheet-filter-search"
        />
        <div className="sheet-filter-list" role="listbox" aria-multiselectable="true" data-testid="sheet-filter-list">
          {column ? (
            <>
              <Checkbox label={search.trim() ? t('filterAllResults') : t('filterAll')} checked={allShown} onChange={toggleAll} testId="sheet-filter-all" />
              {shown.map((value) => (
                <Checkbox
                  key={`${value.text} ${keyOf(value)}`}
                  label={
                    <>
                      <span className="sheet-filter-text">{[label(value.text), toldApart(value)].filter(Boolean).join(' · ')}</span>
                      <span className="sheet-filter-count">({value.count})</span>
                    </>
                  }
                  checked={checked.has(keyOf(value))}
                  onChange={() => {
                    const next = new Set(checked)
                    if (next.has(keyOf(value))) next.delete(keyOf(value))
                    else next.add(keyOf(value))
                    setChecked(next)
                  }}
                  testId={`sheet-filter-item-${value.date ?? value.text}`}
                />
              ))}
              {column.blanks && !search.trim() ? (
                <Checkbox
                  label={
                    <>
                      <span className="sheet-filter-text">{t('filterBlanks')}</span>
                      <span className="sheet-filter-count">({column.blanks.count})</span>
                    </>
                  }
                  checked={blanks}
                  onChange={() => setBlanks(!blanks)}
                  testId="sheet-filter-blanks"
                />
              ) : null}
              {column.unlisted ? <div className="sheet-filter-none" data-testid="sheet-filter-unlisted">{t('filterUnlisted', { count: column.unlisted })}</div> : null}
              {!shown.length && search.trim() ? <div className="sheet-filter-none">{t('filterNoMatch')}</div> : null}
            </>
          ) : null}
        </div>
        <div className="sheet-filter-actions">
          <Button variant="secondary" onClick={() => void filterBy({ clear: true })} disabled={!column?.criterion} data-testid="sheet-filter-clear">
            {t('filterClear')}
          </Button>
          <span className="sheet-filter-spacer" />
          <Button variant="primary" onClick={apply} disabled={!column} data-testid="sheet-filter-ok">
            {t('ok')}
          </Button>
          <Button variant="secondary" onClick={close} data-testid="sheet-filter-cancel">
            {t('cancel')}
          </Button>
        </div>
      </div>
      {/* A window's keys are its own, as the menu's are; the frame saves. */}
      <div style={{ display: 'contents' }} onKeyDown={(event) => (isSaveKey(event) ? undefined : event.stopPropagation())}>
        {custom ? (
          <Modal open onOpenChange={(open) => (open ? undefined : setCustom(null))}>
            <ModalContent size="sm" dismissible={false} aria-describedby={undefined} data-testid="sheet-filter-custom">
              <ModalHeader>
                <ModalTitle>{t('filterCustomTitle')}</ModalTitle>
              </ModalHeader>
              <ModalBody>
                <p className="sheet-filter-custom-label">{t('filterShowRows', { column: column?.header || column?.column || '' })}</p>
                <div className="sheet-filter-custom-row">
                  <Select value={custom.operator} onChange={(event) => setCustom({ ...custom, operator: event.target.value })} data-testid="sheet-filter-custom-op">
                    {OPERATORS.map((op) => (
                      <option key={op} value={op}>
                        {t(OPERATOR_KEYS[op] ?? 'filterEquals')}
                      </option>
                    ))}
                  </Select>
                  <TextInput value={custom.value} onChange={(event) => setCustom({ ...custom, value: event.target.value })} autoFocus data-testid="sheet-filter-custom-value" />
                </div>
                <RadioGroup
                  label={t('filterJoin')}
                  orientation="horizontal"
                  value={custom.and ? 'and' : 'or'}
                  onChange={(join) => setCustom({ ...custom, and: join === 'and' })}
                  options={[
                    { value: 'and', label: t('filterAnd'), testId: 'sheet-filter-custom-and' },
                    { value: 'or', label: t('filterOr'), testId: 'sheet-filter-custom-or' },
                  ]}
                />
                <div className="sheet-filter-custom-row">
                  <Select value={custom.secondOperator} onChange={(event) => setCustom({ ...custom, secondOperator: event.target.value })} data-testid="sheet-filter-custom-op2">
                    {OPERATORS.map((op) => (
                      <option key={op} value={op}>
                        {t(OPERATOR_KEYS[op] ?? 'filterEquals')}
                      </option>
                    ))}
                  </Select>
                  <TextInput value={custom.secondValue} onChange={(event) => setCustom({ ...custom, secondValue: event.target.value })} data-testid="sheet-filter-custom-value2" />
                </div>
              </ModalBody>
              <ModalFooter className="sheet-dialog-actions">
                <Button
                  variant="primary"
                  disabled={!custom.value.trim()}
                  onClick={() => {
                    const second = custom.secondValue.trim() ? { secondOperator: custom.secondOperator, secondValue: custom.secondValue.trim() } : {}
                    setCustom(null)
                    void filterBy({ custom: { operator: custom.operator, value: custom.value.trim(), ...second, and: custom.and } })
                  }}
                  data-testid="sheet-filter-custom-ok"
                >
                  {t('ok')}
                </Button>
                <Button variant="secondary" onClick={() => setCustom(null)} data-testid="sheet-filter-custom-cancel">
                  {t('cancel')}
                </Button>
              </ModalFooter>
            </ModalContent>
          </Modal>
        ) : null}
        {top ? (
          <Modal open onOpenChange={(open) => (open ? undefined : setTop(null))}>
            <ModalContent size="sm" dismissible={false} aria-describedby={undefined} data-testid="sheet-filter-top">
              <ModalHeader>
                <ModalTitle>{t('filterTopTitle')}</ModalTitle>
              </ModalHeader>
              <ModalBody>
                <div className="sheet-filter-custom-row">
                  <Select value={top.bottom ? 'bottom' : 'top'} onChange={(event) => setTop({ ...top, bottom: event.target.value === 'bottom' })} data-testid="sheet-filter-top-which">
                    <option value="top">{t('filterLargest')}</option>
                    <option value="bottom">{t('filterSmallest')}</option>
                  </Select>
                  <TextInput value={top.count} inputMode="numeric" onChange={(event) => setTop({ ...top, count: event.target.value.replace(/[^0-9]/g, '') })} data-testid="sheet-filter-top-count" />
                  <Select value={top.percent ? 'percent' : 'items'} onChange={(event) => setTop({ ...top, percent: event.target.value === 'percent' })} data-testid="sheet-filter-top-unit">
                    <option value="items">{t('filterItems')}</option>
                    <option value="percent">{t('filterPercent')}</option>
                  </Select>
                </div>
              </ModalBody>
              <ModalFooter className="sheet-dialog-actions">
                <Button
                  variant="primary"
                  disabled={!Number(top.count)}
                  onClick={() => {
                    setTop(null)
                    void filterBy({ top: { count: top.percent ? Math.min(100, Number(top.count)) / 100 : Math.min(500, Number(top.count)), bottom: top.bottom, percent: top.percent } })
                  }}
                  data-testid="sheet-filter-top-ok"
                >
                  {t('ok')}
                </Button>
                <Button variant="secondary" onClick={() => setTop(null)} data-testid="sheet-filter-top-cancel">
                  {t('cancel')}
                </Button>
              </ModalFooter>
            </ModalContent>
          </Modal>
        ) : null}
        {period ? (
          <Modal open onOpenChange={(open) => (open ? undefined : setPeriod(null))}>
            <ModalContent size="sm" dismissible={false} aria-describedby={undefined} data-testid="sheet-filter-period">
              <ModalHeader>
                <ModalTitle>{t('filterPeriod')}</ModalTitle>
              </ModalHeader>
              <ModalBody>
                <p className="sheet-filter-custom-label">{t('filterShowRows', { column: column?.header || column?.column || '' })}</p>
                <Select value={period} onChange={(event) => setPeriod(event.target.value)} aria-label={t('filterPeriod')} data-testid="sheet-filter-period-which">
                  {(
                    [
                      ['filterPeriodToday', PERIODS_FROM_TODAY],
                      ['filterPeriodAnyYear', PERIODS_ANY_YEAR],
                    ] as const
                  ).map(([group, periods]) => (
                    <optgroup key={group} label={t(group)}>
                      {periods.map((value) => (
                        <option key={value} value={value}>
                          {t(`period:${value}`)}
                        </option>
                      ))}
                    </optgroup>
                  ))}
                </Select>
              </ModalBody>
              <ModalFooter className="sheet-dialog-actions">
                <Button
                  variant="primary"
                  onClick={() => {
                    setPeriod(null)
                    void filterBy({ criterion: { kind: 'timePeriod', period } })
                  }}
                  data-testid="sheet-filter-period-ok"
                >
                  {t('ok')}
                </Button>
                <Button variant="secondary" onClick={() => setPeriod(null)} data-testid="sheet-filter-period-cancel">
                  {t('cancel')}
                </Button>
              </ModalFooter>
            </ModalContent>
          </Modal>
        ) : null}
      </div>
    </>
  )
}
