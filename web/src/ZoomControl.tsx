/**
 * The zoom of the grid in the status bar and in View › Zoom: − and + go 10 points at a time to a multiple of 10, the slider covers
 * 10%–400%, and the percentage opens the zoom choices: 50% to 200%, a percentage typed in, and Zoom
 * to Selection. There is no Fit: a sheet has no page to fit, and fitting the whole sheet made it a
 * dot.
 */
import { useState } from 'react'
import { ZoomInIcon as ZoomIn } from '@kition/tessera/icons/react'
import { Button, MenuButton, MenuItem, MenuSeparator, RibbonMenu, TextInput, ZoomControl as TesseraZoom, useKitEditor } from '@kition/sdk/editor'
import { MAX_ZOOM, MIN_ZOOM, clampZoom } from './zoom'
import { backToGrid } from './sheet'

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

/** The choices: the presets, a percentage typed in, and Zoom to Selection. */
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

/**
 * The status bar's zoom: Tessera's, − and + in tens and no Fit, the slider giving the keyboard back
 * to the grid when let go, and the percentage that opens the choices.
 */
export function ZoomControl(actions: ZoomActions) {
  const { t } = useKitEditor()
  const { zoom, zoomTo } = actions
  return (
    <TesseraZoom
      zoom={clampZoom(zoom)}
      onZoom={zoomTo}
      min={MIN_ZOOM}
      max={MAX_ZOOM}
      step="tens"
      labels={{ out: t('zoomOut'), in: t('zoomIn'), slider: t('zoomMenu') }}
      onSlideEnd={backToGrid}
      testId="sheet-zoom"
      renderValue={() => (
        <MenuButton
          placement="auto"
          align="end"
          trigger={({ open, toggle }) => (
            <Button variant="ghost" className="sheet-zoom-value" aria-expanded={open} aria-haspopup="menu" title={t('zoomMenu')} onClick={toggle} data-testid="kit-zoom">
              {Math.round(zoom * 100)}%
            </Button>
          )}
        >
          <ZoomChoices {...actions} testId="sheet-zoom-menu" />
        </MenuButton>
      )}
    />
  )
}

/** View › Zoom: the same choices as the status bar's percentage. */
export function ZoomMenu(actions: ZoomActions & { primary?: boolean }) {
  const { t } = useKitEditor()
  return (
    <RibbonMenu icon={ZoomIn} label={t('zoomMenu')} size="large" testId="sheet-view-zoom" primary>
      <ZoomChoices {...actions} testId="sheet-view-zoom-menu" />
    </RibbonMenu>
  )
}
