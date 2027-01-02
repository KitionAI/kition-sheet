import { MenuItem, RibbonButton, RibbonGroup, RibbonMenu, useEngineQuery, useKitEditor } from '@kition/base/editor'
import { Gallery } from '@kition/tessera/ui'
import { DatabaseIcon as Database, HeadingIcon as Heading, PaletteIcon as Palette, PanelRightIcon as PanelRight, RefreshCwIcon as Refresh, Rows3Icon as Rows, SigmaIcon as Sigma, Table2Icon as Table2, TrashIcon as Trash } from '@kition/tessera/icons/react'
import type { Pivot, PivotStep } from '../pivotFields'
import { runPivot } from '../pivotRun'
import type { PivotInfo } from '../sheet'
import { Thumbnail } from '../TableStyles'
import { openChangeSource, openValueSettings } from './pivotWindows'

/** The PivotTable tab: its values, its data, the table itself, and what is shown of it. */
export function PivotAnalyzeTab({ info, pivot, fieldList, onFieldList }: { info: PivotInfo; pivot: Pivot | null; fieldList: boolean; onFieldList: (shown: boolean) => void }) {
  const editor = useKitEditor()
  const { t } = editor
  const run = (command: string, params: Record<string, unknown> = {}) => void runPivot(editor, { command, params: { pivot: info.id, ...params } })
  return (
    <>
      <RibbonGroup label={t('pivotShow')} icon={PanelRight}>
        <RibbonButton icon={PanelRight} label={t('pivotFieldList')} size="large" primary pressed={fieldList} onClick={() => onFieldList(!fieldList)} data-testid="sheet-pivot-field-list" />
        <RibbonButton icon={Heading} label={t('pivotHeaders')} size="large" pressed={pivot?.showHeaders === true} disabled={!pivot} onClick={() => run('pivot.layout', { showHeaders: !pivot?.showHeaders })} data-testid="sheet-pivot-headers" />
      </RibbonGroup>
      <RibbonGroup label={t('pivotArea:values')} icon={Sigma}>
        <RibbonMenu icon={Sigma} label={t('pivotValueSettings')} size="large" disabled={!pivot?.values.length} testId="sheet-pivot-value-settings">
          {pivot?.values.map((value) => <MenuItem key={value.name} label={value.name} onSelect={() => openValueSettings(editor, pivot, value)} />)}
        </RibbonMenu>
      </RibbonGroup>
      <RibbonGroup label={t('pivotData')} icon={Database}>
        <RibbonButton icon={Refresh} label={t('pivotRefresh')} size="large" primary onClick={() => run('pivot.refresh')} data-testid="sheet-pivot-refresh" />
        <RibbonButton icon={Database} label={t('pivotChangeSource')} size="large" onClick={() => openChangeSource(editor, info)} data-testid="sheet-pivot-change-source" />
      </RibbonGroup>
      <RibbonGroup label={t('pivotTable')} icon={Table2}>
        <RibbonButton icon={Trash} label={t('pivotDelete')} size="large" onClick={() => run('pivot.delete')} data-testid="sheet-pivot-delete" />
      </RibbonGroup>
    </>
  )
}

/** The looks the engine draws, of each family: without a colour, then in the theme's six. */
const FAMILIES: Array<[family: 'Light' | 'Medium' | 'Dark', from: number]> = [['Light', 15], ['Medium', 1], ['Dark', 1]]
const mixed = (color: string, part: number) => `color-mix(in srgb, ${color} ${part}%, #FFFFFF)`

/** A style's thumbnail: its heading row, rows, and the line over its total (the engine's `look`). */
function preview(family: string, color: string) {
  const fill = family === 'Light' ? mixed(color, 20) : family === 'Medium' ? color : '#000000'
  const text = family === 'Light' ? '#000000' : '#FFFFFF'
  const line = family === 'Light' ? mixed(color, 60) : color
  return Array.from({ length: 5 }, (_, row) => Array.from({ length: 5 }, () => [row === 0 ? fill : null, row === 0 ? text : null, row === 4 ? line : null, null, null, null] as [string | null, string | null, string | null, null, null, null]))
}

/** The PivotTable Design tab: subtotals, grand totals, the layout of the rows, and the style. */
export function PivotDesignTab({ info, pivot }: { info: PivotInfo; pivot: Pivot | null }) {
  const editor = useKitEditor()
  const { t } = editor
  const colors = useEngineQuery<{ colors: string[] }>('table.styles')?.colors ?? []
  if (!pivot) return null
  const choices = (kind: string, held: string, steps: Array<[id: string, command: string, params: Record<string, unknown>]>) =>
    steps.map(([id, command, params]) => <MenuItem key={id} label={t(`${kind}:${id}`)} checked={held === id} onSelect={() => void runPivot(editor, { command, params: { pivot: info.id, ...params } } satisfies PivotStep)} testId={`sheet-${kind}-${id}`} />)
  const totals = pivot.grandTotalsRows ? (pivot.grandTotalsColumns ? 'on' : 'rows') : pivot.grandTotalsColumns ? 'columns' : 'off'
  return (
    <>
      <RibbonGroup label={t('pivotLayout')} icon={Rows}>
        <RibbonMenu icon={Sigma} label={t('pivotSubtotals')} size="large" testId="sheet-pivot-subtotals">
          {choices('pivotSubtotals', pivot.subtotals, ['none', 'bottom', 'top'].map((mode) => [mode, 'pivot.subtotals', { mode }]))}
        </RibbonMenu>
        <RibbonMenu icon={Table2} label={t('pivotTotals')} size="large" testId="sheet-pivot-totals">
          {choices('pivotTotals', totals, ['off', 'on', 'rows', 'columns'].map((mode) => [mode, 'pivot.grandTotals', { mode }]))}
        </RibbonMenu>
        <RibbonMenu icon={Rows} label={t('pivotReportLayout')} size="large" testId="sheet-pivot-layout">
          {choices('pivotReportLayout', pivot.layout, ['compact', 'outline', 'tabular'].map((layout) => [layout, 'pivot.reportLayout', { layout }]))}
        </RibbonMenu>
      </RibbonGroup>
      <RibbonGroup label={t('pivotStyles')} icon={Palette}>
        <RibbonMenu icon={Palette} label={t('pivotStyles')} size="large" testId="sheet-pivot-styles">
          <div className="sheet-table-gallery sheet-pivot-gallery" data-testid="sheet-pivot-styles-gallery">
            <div className="sheet-table-scroll">
              {FAMILIES.map(([family, from]) => (
                <div key={family} className="sheet-table-group">
                  <div className="sheet-font-heading">{t(`tableGroup:${family.toLowerCase()}`)}</div>
                  <Gallery
                    label={t(`tableGroup:${family.toLowerCase()}`)}
                    cellRole="menuitem"
                    columns={7}
                    cellSize={{ width: 68, height: 48 }}
                    className="sheet-table-grid"
                    selected={pivot.style}
                    items={colors.map((color, index) => ({
                      key: `PivotStyle${family}${from + index}`,
                      label: t('pivotStyleName', { family: t(`tableGroup:${family.toLowerCase()}`), number: index + 1 }),
                      preview: <Thumbnail preview={preview(family, color)} />,
                      testId: `sheet-pivot-style-PivotStyle${family}${from + index}`,
                    }))}
                    onPick={(style) => void runPivot(editor, { command: 'pivot.style', params: { pivot: info.id, style } })}
                  />
                </div>
              ))}
            </div>
          </div>
        </RibbonMenu>
      </RibbonGroup>
    </>
  )
}
