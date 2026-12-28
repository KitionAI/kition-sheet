import { useState } from 'react'
import { CrosshairIcon as Crosshair, EyeIcon as Eye, ScanIcon as Scan, SnowflakeIcon as Snowflake, ZoomInIcon as ZoomIn } from '@kition/tessera/icons/react'
import { Button, Checkbox, CommandTab, MenuItem, MenuSeparator, RibbonButton, RibbonGroup, RibbonItem, RibbonMenu, RibbonStack, TextInput, useKitEditor } from '@kition/base/editor'
import { type SheetInfo } from '../sheet'
import { usePendingToggle } from '../pendingToggle'
import { FocusCellButton, FreezeMenu, GridlineColorMenu } from '../ViewControls'
import { backToGrid } from '../sheet'

/** The zoom presets the choices offer, in percent. */
const PRESETS = [50, 75, 100, 125, 150, 200]

export type ZoomActions = {
  /** The view's zoom now (1 is 100%). */
  zoom: number
  /** Zooms the view to `zoom` (clamped to 10%–400%). */
  zoomTo: (zoom: number) => void
  /** Zooms the view so the selection fills it. */
  toSelection: () => void
}

/**
 * View › Zoom's choices (the status bar's zoom is the editor frame's): the presets, a percentage
 * typed in, and Zoom to Selection. The view's zoom is the person's, never a change of the workbook.
 */
function ZoomChoices({ zoom, zoomTo, toSelection, testId }: ZoomActions & { testId: string }) {
  const { t } = useKitEditor()
  const percent = Math.round(zoom * 100)
  const [typed, setTyped] = useState(String(percent))
  const apply = () => {
    const value = Number(typed.replace('%', '').trim())
    if (Number.isFinite(value) && value > 0) zoomTo(value / 100)
    backToGrid()
  }
  return (
    <>
      {PRESETS.map((value) => (
        <MenuItem key={value} label={`${value}%`} checked={percent === value} onSelect={() => { zoomTo(value / 100); backToGrid() }} testId={`${testId}-${value}`} />
      ))}
      <MenuSeparator />
      <div className="sheet-zoom-custom">
        <span>{t('zoomCustom')}</span>
        <TextInput
          width={70}
          inputMode="numeric"
          aria-label={t('zoomCustom')}
          value={typed}
          onFocus={(event) => event.currentTarget.select()}
          onChange={(event) => setTyped(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== 'Escape') event.stopPropagation()
            if (event.key === 'Enter') {
              event.preventDefault()
              event.currentTarget.parentElement?.querySelector<HTMLButtonElement>('button')?.click()
            }
          }}
          data-testid={`${testId}-field`}
        />
        <span>%</span>
        <Button variant="ghost" onClick={apply} data-testid={`${testId}-apply`}>
          {t('zoomApply')}
        </Button>
      </div>
      <MenuSeparator />
      <MenuItem label={t('zoomToSelection')} onSelect={() => { toSelection(); backToGrid() }} testId={`${testId}-selection`} />
    </>
  )
}

/** The freeze commands the View tab's own Freeze Panes menu runs. */
const FREEZE_COMMANDS = ['view.freezePanes', 'view.freezeRows', 'view.freezeColumns', 'view.freezeTopRow', 'view.freezeFirstColumn', 'view.unfreezePanes']
/** The zoom commands the View tab's own Zoom group replaces (the view's zoom is the person's). */
const ZOOM_COMMANDS = ['view.zoom', 'view.zoomToSelection']

/**
 * The View tab: its Show group, check boxes top to bottom for 显示网格线 (the
 * sheet's gridlines), 显示编辑栏 (the formula bar, the person's) and 显示行号列标 (the headings);
 * then 高亮行列 (the person's highlight of the selection's rows and columns) and Freeze Panes
 * (Freeze Panes in Single line's row itself); Zoom (the status bar's
 * choices), 100% and Zoom to Selection on the view; the engine's other View groups after it. Each box shows what the person last
 * asked for until the engine answers (`usePendingToggle`), so quick clicks each toggle.
 */
export function ViewTab({ info, formulaBar, onFormulaBar, zoom }: { info: SheetInfo; formulaBar: boolean; onFormulaBar: () => void; zoom: ZoomActions }) {
  const { run, enabled, t } = useKitEditor()
  const [gridlines, toggleGridlines] = usePendingToggle('view.gridlines', info.gridlines, (on) => run('view.gridlines', { showGridlines: on }))
  const [headings, toggleHeadings] = usePendingToggle('view.headings', info.headings, (on) => run('view.headings', { showHeadings: on }))
  return (
    <>
      <RibbonGroup id="sheet:show" label={t('showGroup')} icon={Eye}>
        <RibbonStack>
          <RibbonItem primary>
            <span className="sheet-show-option">
              <Checkbox label={t('showGridlines')} checked={gridlines} disabled={!enabled('view.gridlines')} onChange={() => void toggleGridlines()} testId="sheet-show-gridlines" />
            </span>
          </RibbonItem>
          <RibbonItem primary>
            <span className="sheet-show-option">
              <Checkbox label={t('showFormulaBar')} checked={formulaBar} onChange={onFormulaBar} testId="sheet-show-formula-bar" />
            </span>
          </RibbonItem>
          <RibbonItem>
            <span className="sheet-show-option">
              <Checkbox label={t('showHeadings')} checked={headings} disabled={!enabled('view.headings')} onChange={() => void toggleHeadings()} testId="sheet-show-headings" />
            </span>
          </RibbonItem>
        </RibbonStack>
        <GridlineColorMenu info={info} />
      </RibbonGroup>
      <RibbonGroup id="sheet:focus" label={t('focusCell')} icon={Crosshair}>
        <FocusCellButton info={info} place="ribbon" />
      </RibbonGroup>
      <RibbonGroup id="sheet:freeze" label={t('freezePanes')} icon={Snowflake}>
        <FreezeMenu info={info} primary />
      </RibbonGroup>
      <RibbonGroup id="sheet:zoom" label={t('zoomMenu')} icon={ZoomIn}>
        <RibbonMenu icon={ZoomIn} label={t('zoomMenu')} size="large" testId="sheet-view-zoom">
          <ZoomChoices {...zoom} testId="sheet-view-zoom-menu" />
        </RibbonMenu>
        <RibbonButton icon={ZoomIn} label="100%" size="large" onClick={() => { zoom.zoomTo(1); backToGrid() }} data-testid="sheet-view-zoom-100" />
        <RibbonButton icon={Scan} label={t('zoomToSelection')} size="large" onClick={() => { zoom.toSelection(); backToGrid() }} data-testid="sheet-view-zoom-selection" />
      </RibbonGroup>
      <CommandTab menu="View" omit={['Show']} exclude={[...FREEZE_COMMANDS, ...ZOOM_COMMANDS]} />
    </>
  )
}
