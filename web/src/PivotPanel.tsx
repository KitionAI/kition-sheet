import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent as ReactMouseEvent, type PointerEvent as ReactPointerEvent } from 'react'
import { Button, Checkbox, IconButton, MenuButton, MenuItem, MenuSeparator, Panel, SubMenu, TextInput, useKitEditor, type KitEditor } from '@kition/base/editor'
import { ChevronDownIcon as ChevronDown, Columns3Icon as Columns, FunnelIcon as Funnel, GripVerticalIcon as Grip, PlusIcon as Plus, Rows3Icon as Rows, SearchIcon as Search, SigmaIcon as Sigma, XIcon as X } from '@kition/tessera/icons/react'
import { openPivotFilter } from './PivotFilter'
import { PIVOT_AREAS, boxOf, chosen, dropped, droppedOn, fieldsLike, landsAt, movesOf, spelled, ticked, type Choice, type Dragged, type DropPlace, type Pivot, type PivotArea, type PivotAxisField, type PivotStep, type PlacedField } from './pivotFields'
import { runPivot } from './pivotRun'
import { openChangeSource, openValueSettings } from './ribbon/pivotWindows'
import { backToGrid } from './sheet'

const AREA_ICONS = { filters: Funnel, columns: Columns, rows: Rows, values: Sigma }
/** How far the pointer goes before a press on a field is a drag, px. */
const DRAG_AFTER = 4
const GROUPS = ['none', 'days', 'months', 'quarters', 'years'] as const

/** Runs what `make` finds to do to the table as it is then; nothing when it finds none. */
export type PivotAct = (make: (now: Pivot) => PivotStep | null) => void

/**
 * What `pivot.fields` says of table `id`: asked again when the workbook changed, not for each move of the selection.
 * `act` changes it, one step after another: with much data one takes a moment, and the next, done on a panel that does
 * not show the first yet, goes by the table that one left.
 */
export function usePivot(editor: Pick<KitEditor, 'query' | 'session' | 'report' | 't'>, id: number | null): { pivot: Pivot | null; act: PivotAct } {
  const { query, session, report, t } = editor
  const [pivot, setPivot] = useState<Pivot | null>(null)
  /** The table as it is; null from a step on, until it is read again. */
  const now = useRef<Pivot | null>(null)
  const last = useRef<Promise<void>>(Promise.resolve())
  const revision = session.info?.revision ?? session.change.revision
  const read = useCallback(async (table: number) => {
    const answer = await query<Pivot>('pivot.fields', { pivot: table })
    return answer && spelled(answer)
  }, [query])
  useEffect(() => {
    now.current = null
    if (id == null || !session.doc) return undefined
    let stale = false
    void read(id).then((answer) => {
      if (stale) return
      now.current = answer
      setPivot(answer)
    })
    return () => {
      stale = true
    }
  }, [id, read, revision, session.doc])
  const act: PivotAct = (make) => {
    if (id == null) return
    const step = async () => {
      const table = now.current?.id === id ? now.current : await read(id)
      const made = table && make(table)
      if (!made) return
      await runPivot(editor, made)
      // (Also what was asked for before the step, and answered during it.)
      now.current = null
    }
    last.current = last.current.then(step).catch((error: unknown) => report(t('commandFailed'), error))
  }
  return { pivot: pivot?.id === id ? pivot : null, act }
}

type Drag = { what: Dragged; label: string; x: number; y: number; place: DropPlace | null }

/** Dragging a field: a press that moves carries its name with the pointer, and shows where it would land. Escape gives it up. */
function useFieldDrag(onDrop: (what: Dragged, place: DropPlace | null) => void) {
  const [drag, setDrag] = useState<Drag | null>(null)
  const boxes = useRef(new Map<PivotArea, HTMLElement>())
  const latest = useRef(onDrop)
  latest.current = onDrop
  const stop = useRef<(() => void) | null>(null)
  useEffect(() => () => stop.current?.(), [])

  const placeAt = (x: number, y: number): DropPlace | null => {
    for (const [area, box] of boxes.current) {
      const edge = box.getBoundingClientRect()
      if (x < edge.left || x > edge.right || y < edge.top || y > edge.bottom) continue
      return { area, gap: landsAt([...box.querySelectorAll('[data-pivot-item]')].map((row) => row.getBoundingClientRect()), y) }
    }
    return null
  }
  const press = (what: Dragged, label: string) => (event: ReactPointerEvent<HTMLElement>) => {
    if (event.button !== 0 || stop.current) return
    const from = { x: event.clientX, y: event.clientY }
    let held: Drag | null = null
    const move = (now: PointerEvent) => {
      if (now.pointerId !== event.pointerId) return
      if (!held && Math.hypot(now.clientX - from.x, now.clientY - from.y) < DRAG_AFTER) return
      held = { what, label, x: now.clientX, y: now.clientY, place: placeAt(now.clientX, now.clientY) }
      setDrag(held)
    }
    const end = () => {
      window.removeEventListener('pointermove', move, true)
      window.removeEventListener('pointerup', up, true)
      window.removeEventListener('pointercancel', end, true)
      window.removeEventListener('blur', end)
      window.removeEventListener('keydown', key, true)
      stop.current = null
      setDrag(null)
    }
    const up = (now: PointerEvent) => {
      if (now.pointerId !== event.pointerId) return
      const dropped = held
      end()
      if (!dropped) return
      // The release of a drag is no click: it neither ticks the field nor opens its menu.
      const click = (pressed: globalThis.MouseEvent) => {
        pressed.preventDefault()
        pressed.stopPropagation()
      }
      window.addEventListener('click', click, { capture: true, once: true })
      window.setTimeout(() => window.removeEventListener('click', click, true))
      latest.current(what, placeAt(now.clientX, now.clientY))
    }
    const key = (pressed: globalThis.KeyboardEvent) => {
      if (pressed.key !== 'Escape' || !held) return
      pressed.preventDefault()
      pressed.stopPropagation()
      end()
    }
    window.addEventListener('pointermove', move, true)
    window.addEventListener('pointerup', up, true)
    window.addEventListener('pointercancel', end, true)
    window.addEventListener('blur', end)
    window.addEventListener('keydown', key, true)
    stop.current = end
  }
  const box = (area: PivotArea) => (element: HTMLElement | null) => {
    if (element) boxes.current.set(area, element)
    else boxes.current.delete(area)
  }
  return { drag, press, box }
}

/** A key pressed in the panel is the panel's, not the grid's (Tab would go to the next cell); Escape goes back to the grid. */
function panelKey(event: ReactKeyboardEvent) {
  if (event.metaKey || event.ctrlKey || /^F\d/.test(event.key)) return
  event.stopPropagation()
  if (event.key === 'Escape' && !event.defaultPrevented && event.currentTarget.contains(event.target as Node)) backToGrid()
}
/** The mouse leaves the keyboard where it is, with the grid as a rule, but in the search. */
function panelPress(event: ReactMouseEvent) {
  if (!(event.target instanceof Element && event.target.closest('[data-testid=sheet-pivot-search]'))) event.preventDefault()
}

/**
 * The field list of the pivot table the active cell is in, right of the grid: its source's fields with a tick for those
 * in use, and the four boxes that say where each one goes. A field is ticked, dragged into or between the boxes, or moved
 * with its menu; each is one step to undo.
 */
export function PivotPanel({ pivot, act, onClose }: { pivot: Pivot | null; act: PivotAct; onClose: () => void }) {
  const editor = useKitEditor()
  const { t } = editor
  const [search, setSearch] = useState('')
  const { drag, press, box } = useFieldDrag((what, place) => pivot && act((now) => droppedOn(now, pivot, what, place)))
  const found = pivot ? fieldsLike(pivot.fields, search) : []
  // A field moved from its menu with the keyboard takes the keyboard along: its button in the old box is gone.
  const body = useRef<HTMLDivElement>(null)
  const moved = useRef<{ area: PivotArea; source: string } | null>(null)
  useLayoutEffect(() => {
    const last = moved.current
    moved.current = null
    if (!last || !pivot || document.activeElement !== document.body) return
    const item = boxOf(pivot, last.area).find(({ source }) => source === last.source)
    const id = item ? `sheet-pivot-item-${item.key}` : `sheet-pivot-add-${last.area}`
    ;[...(body.current?.querySelectorAll<HTMLElement>('[data-testid]') ?? [])].find((element) => element.dataset.testid === id)?.focus()
  }, [pivot])
  return (
    <Panel
      side="right"
      width={264}
      className="sheet-pivot-panel"
      data-dragging={drag ? '' : undefined}
      onKeyDown={panelKey}
      onMouseDown={panelPress}
      bodyRef={body}
      title={t('pivotFields')}
      actions={<IconButton icon={X} size="2xs" label={t('close')} onClick={onClose} data-testid="sheet-pivot-close" />}
      testId="sheet-pivot-panel"
      before={
        pivot?.error ? null : (
          <div className="sheet-pivot-search">
            <TextInput size="2xs" prefix={<Search size={12} aria-hidden="true" />} value={search} onChange={(event) => setSearch(event.target.value)} placeholder={t('pivotSearch')} aria-label={t('pivotSearch')} data-testid="sheet-pivot-search" />
          </div>
        )
      }
    >
      {pivot?.error ? (
        <div className="sheet-pivot-lost" data-testid="sheet-pivot-lost">
          <p>{t('pivotSourceLost', { source: pivot.source })}</p>
          <Button size="2xs" variant="secondary" onClick={() => openChangeSource(editor, pivot)}>{t('pivotChangeSource')}</Button>
        </div>
      ) : null}
      {pivot && !pivot.error ? (
        <>
          <div className="sheet-pivot-list" role="group" aria-label={t('pivotFields')} data-testid="sheet-pivot-list">
            {found.map((field) => (
              <div key={field.name} className="sheet-pivot-field" title={field.name} onPointerDown={press({ from: null, field: field.name }, field.name)} data-testid={`sheet-pivot-field-${field.name}`}>
                <Checkbox label={field.name} checked={field.areas.length > 0} onChange={(on) => act((now) => ticked(now, field, on))} testId={`sheet-pivot-tick-${field.name}`} />
                <Grip size={12} aria-hidden="true" />
              </div>
            ))}
            {found.length ? null : <p className="sheet-pivot-none">{t('pivotSearchNone')}</p>}
          </div>
          <p className="sheet-pivot-hint">{t('pivotDragHint')}</p>
          <div className="sheet-pivot-boxes">
            {PIVOT_AREAS.map((area) => {
              const Icon = AREA_ICONS[area]
              const items = boxOf(pivot, area)
              const gap = drag?.place?.area === area ? drag.place.gap : undefined
              return (
                <section key={area} ref={box(area)} className="sheet-pivot-box" aria-label={t(`pivotArea:${area}`)} data-over={gap == null ? undefined : ''} data-testid={`sheet-pivot-box-${area}`}>
                  <header>
                    <Icon size={12} aria-hidden="true" />
                    <span>{t(`pivotArea:${area}`)}</span>
                    <MenuButton
                      portal
                      align="end"
                      maxHeight={280}
                      menuTestId={`sheet-pivot-add-${area}-menu`}
                      emptyText={t('pivotAllThere')}
                      trigger={({ open, toggle }) => <IconButton icon={Plus} size="4xs" label={t('pivotAddTo', { area: t(`pivotArea:${area}`) })} aria-haspopup="menu" aria-expanded={open} onClick={toggle} data-testid={`sheet-pivot-add-${area}`} />}
                    >
                      {pivot.fields
                        .filter((field) => area === 'values' || !field.areas.includes(area))
                        .map((field) => <MenuItem key={field.name} label={field.name} onSelect={() => act((now) => dropped(now, { from: null, field: field.name }, { area }))} />)}
                    </MenuButton>
                  </header>
                  <div className="sheet-pivot-items">
                    {items.map((item, index) => (
                      <PivotItem key={item.key} pivot={pivot} item={item} gap={gap === index ? 'before' : gap === items.length && index === items.length - 1 ? 'after' : undefined} onPointerDown={press(item, item.label)} editor={editor} choose={(what) => {
                        moved.current = { area: 'move' in what && what.move !== 'up' && what.move !== 'down' ? what.move : item.from, source: item.source }
                        act((now) => chosen(now, item, what))
                      }} />
                    ))}
                    {items.length ? null : <span className="sheet-pivot-empty">{t('pivotDropHere')}</span>}
                  </div>
                </section>
              )
            })}
          </div>
        </>
      ) : null}
      {drag ? <div className="sheet-pivot-carried" style={{ left: drag.x + 10, top: drag.y + 8 }} aria-hidden="true">{drag.label}</div> : null}
    </Panel>
  )
}

/** A field in a box: a press opens what can be done with it, a drag moves it. */
function PivotItem({ pivot, item, gap, onPointerDown, editor, choose }: {
  pivot: Pivot
  item: PlacedField
  gap?: 'before' | 'after'
  onPointerDown: (event: ReactPointerEvent<HTMLElement>) => void
  editor: KitEditor
  choose: (what: Choice) => void
}) {
  const { t } = editor
  const testId = `sheet-pivot-item-${item.key}`
  const axis: PivotAxisField | undefined = item.from === 'rows' || item.from === 'columns' ? pivot[item.from][item.index] : undefined
  const date = pivot.fields.find((field) => field.name === item.source)?.date === true
  // The items of the innermost field have nothing under them to fold.
  const folds = axis != null && item.index < pivot[item.from].length - 1
  const moves = movesOf(pivot, item)
  const move = ({ id, step }: (typeof moves)[number]) => (
    <MenuItem key={id} label={id === 'up' || id === 'down' ? t(`pivotMove:${id}`) : t('pivotMoveTo', { area: t(`pivotArea:${id}`) })} disabled={!step} onSelect={() => choose({ move: id })} testId={`${testId}-${id}`} />
  )
  const remove = <MenuItem label={t('pivotRemove')} onSelect={() => choose({ remove: true })} testId={`${testId}-remove`} />
  return (
    <div data-pivot-item={item.field} data-gap={gap} data-lost={item.lost ? '' : undefined} className="sheet-pivot-item">
      <MenuButton
        portal
        menuTestId={`${testId}-menu`}
        trigger={({ open, toggle }) => (
          <button type="button" title={item.lost ? t('pivotFieldLost', { field: item.source }) : item.label} aria-haspopup="menu" aria-expanded={open} onClick={toggle} onPointerDown={onPointerDown} data-testid={testId}>
            <span>{item.label}</span>
            {item.filtered ? <Funnel size={10} role="img" aria-label={t('pivotFiltered')} /> : null}
            <ChevronDown size={11} aria-hidden="true" />
          </button>
        )}
      >
        {item.lost ? (
          <>
            <MenuItem label={t('pivotFieldLost', { field: item.source })} disabled onSelect={() => undefined} testId={`${testId}-lost`} />
            <MenuSeparator />
            {remove}
          </>
        ) : (
          <>
            {moves.slice(0, 2).map(move)}
            <MenuSeparator />
            {moves.slice(2).map(move)}
            {axis ? (
              <>
                <MenuSeparator />
                {(['asc', 'desc', 'none'] as const).map((order) => (
                  <MenuItem key={order} label={t(`pivotSort:${order}`)} checked={axis.sort === order} onSelect={() => choose({ sort: order })} testId={`${testId}-sort-${order}`} />
                ))}
              </>
            ) : null}
            {axis && date ? (
              <SubMenu label={t('pivotGroup')} path="Pivot/Group" testId={`${testId}-group`}>
                {GROUPS.map((by) => (
                  <MenuItem key={by} label={t(`pivotGroup:${by}`)} checked={axis.group === by} onSelect={() => choose({ group: by })} testId={`${testId}-group-${by}`} />
                ))}
              </SubMenu>
            ) : null}
            {folds
              ? [false, true].map((collapse) => (
                  <MenuItem key={String(collapse)} label={t(collapse ? 'pivotCollapse' : 'pivotExpand')} disabled={!collapse && !axis.collapsed.length} onSelect={() => choose({ collapse })} testId={`${testId}-${collapse ? 'collapse' : 'expand'}`} />
                ))
              : null}
            <MenuSeparator />
            {item.from === 'values' ? (
              <MenuItem label={t('pivotValueSettings')} onSelect={() => openValueSettings(editor, pivot, pivot.values[item.index])} testId={`${testId}-settings`} />
            ) : (
              <MenuItem label={t('pivotFilter')} onSelect={() => openPivotFilter({ pivot: pivot.id, field: item.field })} testId={`${testId}-filter`} />
            )}
            {remove}
          </>
        )}
      </MenuButton>
    </div>
  )
}
