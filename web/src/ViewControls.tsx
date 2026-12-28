import { useEffect, useRef } from 'react'
import { CrosshairIcon as Crosshair, Grid3x3Icon as Grid3x3, SnowflakeIcon as Snowflake } from '@kition/tessera/icons/react'
import { ColorGrid, IconButton, MenuButton, MenuItem, MenuSeparator, RibbonButton, RibbonMenu, useKitEditor, useReadOnly } from '@kition/base/editor'
import { RibbonSplit, RibbonSplitArrow, useDropPanelClose } from '@kition/tessera/ui'
import { FOCUS_COLORS, GRIDLINE_COLORS, backToGrid, cellParts, columnLetters, type SheetInfo } from './sheet'
import { usePendingToggle } from './pendingToggle'

/**
 * Freeze Panes (开始 › 冻结窗格, 视图 › 冻结窗格): 取消冻结 first while panes are
 * frozen, then 冻结至第 4 行 B 列, 冻结至第 4 行 and 冻结至第 B 列 for the active cell (each only
 * when it would freeze something), 冻结首行 and 冻结首列. Pointing at a choice previews it on the
 * grid (an engine overlay); each choice replaces the frozen panes. A choice closes the Single line
 * panel it was made in and gives the grid the keyboard back. `primary` puts it in
 * Single line's row itself.
 */
export function FreezeMenu({ info, size = 'large' }: { info: SheetInfo; size?: 'large' | 'small'; primary?: boolean }) {
  const { enabled, t } = useKitEditor()
  const readOnly = useReadOnly()
  return (
    <RibbonMenu icon={Snowflake} label={t('freezePanes')} size={size} disabled={readOnly || !enabled('view.freezeTopRow')} testId="sheet-freeze">
      <FreezeItems info={info} />
    </RibbonMenu>
  )
}

function FreezeItems({ info }: { info: SheetInfo }) {
  const { run, t } = useKitEditor()
  // The Single line panel the menu was opened from (Home › Cells' More panel), closed by a choice.
  // An Escape would only close the menu, which is still open while its row is chosen.
  const closePanel = useDropPanelClose()
  const { row, colIndex } = cellParts(info.active)
  const above = row - 1
  const left = colIndex - 1
  const frozen = info.freeze[0] > 0 || info.freeze[1] > 0
  // The preview shown (rows, columns), so each change is asked of the engine once.
  const shownPreview = useRef<string | null>(null)
  const preview = (rows: number, cols: number) => {
    const key = rows || cols ? `${rows},${cols}` : null
    if (key === shownPreview.current) return
    shownPreview.current = key
    void run('editor.freezePreview', key ? { rows, cols } : {})
  }
  // The preview goes when the menu closes, whatever closed it.
  const runner = useRef(run)
  runner.current = run
  useEffect(
    () => () => {
      if (shownPreview.current) void runner.current('editor.freezePreview', {})
    },
    [],
  )
  // A choice ends the preview in the engine itself.
  const choose = (command: string, params: Record<string, unknown> = {}) => {
    shownPreview.current = null
    closePanel?.()
    void run(command, params).finally(backToGrid)
  }
  // The pointer or the keys on a choice preview it, and so does the first row the menu focuses
  // as it opens (`hoverOnOpen`); the pointer leaving a row ends its preview.
  const item = (label: string, rows: number, cols: number, command: string, params: Record<string, unknown>, testId: string) => (
    <MenuItem
      key={testId}
      label={label}
      onHover={() => preview(rows, cols)}
      hoverOnOpen
      onPointerLeave={() => shownPreview.current != null && preview(0, 0)}
      onSelect={() => choose(command, params)}
      testId={testId}
    />
  )
  const cell = info.active
  return (
    <>
      {frozen ? (
        <>
          <MenuItem label={t('unfreezePanes')} onSelect={() => choose('view.unfreezePanes')} testId="sheet-freeze-off" />
          <MenuSeparator />
        </>
      ) : null}
      {above > 0 && left > 0 ? item(t('freezeAt', { row: above, col: columnLetters(left) }), above, left, 'view.freezePanes', { cell }, 'sheet-freeze-at') : null}
      {above > 0 ? item(t('freezeRowsAt', { row: above }), above, 0, 'view.freezeRows', { cell }, 'sheet-freeze-rows') : null}
      {left > 0 ? item(t('freezeColsAt', { col: columnLetters(left) }), 0, left, 'view.freezeColumns', { cell }, 'sheet-freeze-cols') : null}
      {item(t('freezeTopRow'), 1, 0, 'view.freezeTopRow', {}, 'sheet-freeze-top-row')}
      {item(t('freezeFirstColumn'), 0, 1, 'view.freezeFirstColumn', {}, 'sheet-freeze-first-column')}
    </>
  )
}

/** The highlight colours, two rows of six; the colour in use is ringed. Choosing one keeps the highlight on or off. */
function FocusPalette({ info, testId }: { info: SheetInfo; testId: string }) {
  const { run, t } = useKitEditor()
  return (
    <div className="sheet-focus-palette" role="group" aria-label={t('focusCellColors')}>
      <ColorGrid
        colors={FOCUS_COLORS.map((color, index) => ({ color, label: t('focusCellColor', { index: index + 1 }), testId: `${testId}-${index}` }))}
        selected={info.focusColor}
        onPick={(color) => void run('view.focusCell', { color }).finally(backToGrid)}
        testId={testId}
      />
    </div>
  )
}

/**
 * 高亮行列 as a split button: the upper part turns the highlight on and off (pressed while on), the
 * arrow below opens the colours. `place` is where it shows: the View tab or the status bar; both
 * share what the person last asked for until the engine answers (`usePendingToggle`).
 */
export function FocusCellButton({ info, place }: { info: SheetInfo; place: 'ribbon' | 'status' }) {
  const { run, t } = useKitEditor()
  const ribbon = place === 'ribbon'
  const testId = ribbon ? 'sheet-focus' : 'sheet-status-focus'
  const [shown, click] = usePendingToggle('view.focusCell', info.focusCell, (on) => run('view.focusCell', { focusCell: on }))
  const toggle = () => void click().finally(backToGrid)
  const colors = (
    <MenuButton placement={ribbon ? 'below' : 'auto'} trigger={({ open, toggle: flip }) => <RibbonSplitArrow label={t('focusCellColors')} open={open} onClick={flip} data-testid={`${testId}-arrow`} />}>
      <FocusPalette info={info} testId={`${testId}-colors`} />
    </MenuButton>
  )
  return ribbon ? (
    <RibbonSplit size="large" primary>
      <RibbonButton icon={Crosshair} label={t('focusCell')} size="large" pressed={shown} onClick={toggle} data-testid={testId} primary />
      {colors}
    </RibbonSplit>
  ) : (
    <span className="sheet-focus-status">
      <IconButton icon={Crosshair} label={t('focusCell')} pressed={shown} onClick={toggle} data-testid={testId} />
      {colors}
    </span>
  )
}

/** The sheet's gridline colour: automatic, or one of the colours an .xlsx keeps. */
export function GridlineColorMenu({ info }: { info: SheetInfo }) {
  const { run, enabled, t } = useKitEditor()
  const readOnly = useReadOnly()
  return (
    <RibbonMenu icon={Grid3x3} label={t('gridlineColor')} swatch={info.gridColor ?? undefined} disabled={readOnly || !enabled('view.gridlineColor')} testId="sheet-gridline-color">
      <MenuItem label={t('gridlineAuto')} checked={info.gridColor == null} onSelect={() => void run('view.gridlineColor', { color: { auto: true } }).finally(backToGrid)} testId="sheet-gridline-color-auto" />
      <ColorGrid colors={GRIDLINE_COLORS} onPick={(color) => void run('view.gridlineColor', { color: { rgb: color } }).finally(backToGrid)} testId="sheet-gridline-colors" />
    </RibbonMenu>
  )
}
