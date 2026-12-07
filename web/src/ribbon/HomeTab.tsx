import { AArrowDownIcon as AArrowDown, AArrowUpIcon as AArrowUp, TextAlignCenterIcon as AlignCenter, TextAlignStartIcon as AlignLeft, TextAlignEndIcon as AlignRight, AlignVerticalJustifyCenterIcon as AlignVerticalJustifyCenter, AlignVerticalJustifyEndIcon as AlignVerticalJustifyEnd, AlignVerticalJustifyStartIcon as AlignVerticalJustifyStart, ArrowDownWideNarrowIcon as ArrowDownWideNarrow, BaselineIcon as Baseline, BoldIcon as Bold, ClipboardPasteIcon as ClipboardPaste, CopyIcon as Copy, DecimalsArrowLeftIcon as DecimalsArrowLeft, DecimalsArrowRightIcon as DecimalsArrowRight, DollarSignIcon as DollarSign, EraserIcon as Eraser, Grid2x2Icon as Grid2x2, ListIndentDecreaseIcon as IndentDecrease, ListIndentIncreaseIcon as IndentIncrease, ItalicIcon as Italic, PaintBucketIcon as PaintBucket, PercentIcon as Percent, Rows3Icon as Rows3, ScissorsIcon as Scissors, SearchIcon as Search, SigmaIcon as Sigma, StrikethroughIcon as Strikethrough, TableCellsMergeIcon as TableCellsMerge, TablePropertiesIcon as TableProperties, UnderlineIcon as Underline, TextWrapIcon as WrapText, ArrowDownToLineIcon as ArrowDownToLine, FunnelIcon as Funnel, PaletteIcon as Palette, SquarePlusIcon as SquarePlus, SquareMinusIcon as SquareMinus, SquareSplitVerticalIcon as SquareSplitVertical, RotateCcwIcon as RotateCcw } from '@kition/tessera/icons/react'
import { CommandButton, CommandItem, MenuButton, MenuItem, MenuSeparator, RibbonButton, RibbonGroup, RibbonItem, RibbonMenu, RibbonRow, RibbonStack, Select, useKitEditor, useReadOnly } from '@kition/sdk/editor'
import { RibbonSplit, RibbonSplitArrow } from '@kition/tessera/ui'
import { NUMBER_FORMAT_PRESETS, NUMBER_FORMATS, type SheetInfo } from '../sheet'
import { ColorSplit, FontNamePicker, FontSizePicker, FormatPainterButton, shortcutKey } from '../FontControls'
import { askConfirm, openUnhideSheets } from '../SheetDialogs'
import { DeleteMenuItems, InsertMenuItems } from '../LineMenus'
import { FreezeMenu } from '../ViewControls'
import { FormatAsTableMenu } from '../TableStyles'
import { backToGrid } from '../sheet'

const BORDERS: Array<[string, string]> = [
  ['Bottom Border', 'bottom'],
  ['Top Border', 'top'],
  ['Left Border', 'left'],
  ['Right Border', 'right'],
  ['No Border', 'none'],
  ['All Borders', 'all'],
  ['Outside Borders', 'outside'],
  ['Thick Outside Borders', 'thickOutside'],
  ['Bottom Double Border', 'doubleBottom'],
  ['Thick Bottom Border', 'thickBottom'],
  ['Top and Bottom Border', 'topBottom'],
]

const CELL_STYLES = ['Normal', 'Good', 'Bad', 'Neutral', 'Title', 'Heading 1', 'Heading 2', 'Total', 'Accent1']

export function HomeTab({ info, onClipboard, onPasteSpecial, pasteSpecialOff }: { info: SheetInfo; onClipboard: (action: 'cut' | 'copy' | 'paste') => void; onPasteSpecial: () => void; pasteSpecialOff: boolean }) {
  const { run, enabled, phrase: p, t, testId } = useKitEditor()
  // Asked from the engine's count of the cells holding something (the editor's state may lag a
  // selection just made).
  const mergeAsking = (command: string) => {
    const go = () => void run(command, {}).finally(backToGrid)
    void run('select.stats', {}).then((raw) => {
      let filled = 0
      try {
        filled = Number((JSON.parse(String(raw ?? '{}')) as { count?: unknown }).count) || 0
      } catch {
        filled = 0
      }
      if (filled > 1) askConfirm({ title: t('mergeTitle'), message: t('mergeConfirm'), testId: 'sheet-merge-confirm', onOk: go })
      else go()
    })
  }
  const { font = {}, align = {} } = info.style
  const key = shortcutKey()
  const pasteAs = (params: Record<string, unknown>) => void run('edit.pasteSpecial', params).finally(backToGrid)
  const formats = info.style.numberFormat && !NUMBER_FORMATS.includes(info.style.numberFormat) ? [...NUMBER_FORMATS, info.style.numberFormat] : NUMBER_FORMATS

  return (
    <>
      <RibbonGroup label={p('Clipboard')} icon={ClipboardPaste}>
        {/* Format Painter comes first, left of Paste (in Single line it waits in the group's popover, so Home fits at 1024 px). */}
        <FormatPainterButton info={info} />
        <RibbonMenu icon={ClipboardPaste} label={p('Paste')} size="large" testId={`${testId}-paste`}>
          {/* The paste options: values, formatting and transpose at once; Paste Special… the dialog. */}
          <MenuItem label={p('Paste')} disabled={!enabled('edit.paste')} onSelect={() => onClipboard('paste')} testId={`${testId}-paste-text`} />
          <MenuItem label={t('pasteValuesItem')} disabled={pasteSpecialOff} onSelect={() => pasteAs({ what: 'values' })} testId={`${testId}-paste-values`} />
          <MenuItem label={t('pasteFormatsItem')} disabled={pasteSpecialOff} onSelect={() => pasteAs({ what: 'formats' })} testId={`${testId}-paste-formats`} />
          <MenuItem label={t('pasteTransposeItem')} disabled={pasteSpecialOff} onSelect={() => pasteAs({ what: 'all', transpose: true })} testId={`${testId}-paste-transpose`} />
          <MenuSeparator />
          <MenuItem label={t('pasteSpecialItem')} disabled={pasteSpecialOff} onSelect={onPasteSpecial} testId={`${testId}-paste-special`} />
        </RibbonMenu>
        <RibbonStack>
          <RibbonButton icon={Scissors} label={p('Cut')} disabled={!enabled('edit.cut')} onClick={() => onClipboard('cut')} data-testid={`${testId}-cut`} />
          <RibbonButton icon={Copy} label={p('Copy')} disabled={!enabled('edit.copy')} onClick={() => onClipboard('copy')} data-testid={`${testId}-copy`} />
        </RibbonStack>
      </RibbonGroup>

      <RibbonGroup label={p('Font')} icon={Baseline}>
        <RibbonStack>
          <RibbonRow>
            <RibbonItem primary>
              <FontNamePicker info={info} />
            </RibbonItem>
            <RibbonItem primary>
              <FontSizePicker info={info} />
            </RibbonItem>
            <CommandButton command="format.increaseFontSize" icon={AArrowUp} size="icon" label={p('Increase Font Size')} title={p('Increase Font Size')} />
            <CommandButton command="format.decreaseFontSize" icon={AArrowDown} size="icon" label={p('Decrease Font Size')} title={p('Decrease Font Size')} />
          </RibbonRow>
          <RibbonRow>
            <CommandButton command="format.bold" primary icon={Bold} size="icon" pressed={font.bold} label={p('Bold')} title={t('boldTip', { key })} />
            <CommandButton command="format.italic" primary icon={Italic} size="icon" pressed={font.italic} label={p('Italic')} title={t('italicTip', { key })} />
            <CommandButton command="format.underline" icon={Underline} size="icon" pressed={font.underline != null && font.underline !== 'none'} label={p('Underline')} title={t('underlineTip', { key })} />
            <CommandButton command="format.strikethrough" icon={Strikethrough} size="icon" pressed={font.strikethrough === 'single'} label={p('Strikethrough')} title={t('strikeTip', { key })} />
            {/* In the single row; Underline (Cmd+U) gives it
                its place, so the row still fits a 1024-pixel window (tests/modes.mjs). */}
            <RibbonMenu icon={Grid2x2} label={p('Borders')} size="icon" testId="sheet-borders">
              {BORDERS.map(([label, preset]) => (
                <CommandItem key={preset} command="format.borders" params={{ preset }} label={p(label)} />
              ))}
            </RibbonMenu>
            <ColorSplit primary command="format.fillColor" none="none" noneLabel={t('colorNoFill')} icon={PaintBucket} label={p('Fill Color')} store="fillColor" initial="#FFFF00" testId="sheet-fill" />
            <ColorSplit primary command="format.color" none="auto" noneLabel={t('colorAutomatic')} icon={Baseline} label={p('Font Color')} store="fontColor" initial="#FF0000" testId="sheet-font-color" />
          </RibbonRow>
        </RibbonStack>
      </RibbonGroup>

      <RibbonGroup label={p('Alignment')} icon={AlignLeft}>
        <RibbonStack>
          <RibbonRow>
            <CommandButton command="format.alignTop" icon={AlignVerticalJustifyStart} size="icon" pressed={align.vertical === 'top'} label={p('Top Align')} title={p('Top Align')} />
            <CommandButton command="format.alignMiddle" icon={AlignVerticalJustifyCenter} size="icon" pressed={align.vertical === 'center'} label={p('Middle Align')} title={p('Middle Align')} />
            <CommandButton command="format.alignBottom" icon={AlignVerticalJustifyEnd} size="icon" pressed={align.vertical === 'bottom'} label={p('Bottom Align')} title={p('Bottom Align')} />
            <RibbonMenu icon={RotateCcw} label={p('Orientation')} size="icon">
              <CommandItem command="format.orientation" params={{ angle: 'counterclockwise' }} label={p('Angle Counterclockwise')} />
              <CommandItem command="format.orientation" params={{ angle: 'clockwise' }} label={p('Angle Clockwise')} />
              <CommandItem command="format.orientation" params={{ angle: 'vertical' }} label={p('Vertical Text')} />
              <CommandItem command="format.orientation" params={{ angle: 'up' }} label={p('Rotate Text Up')} />
              <CommandItem command="format.orientation" params={{ angle: 'down' }} label={p('Rotate Text Down')} />
            </RibbonMenu>
            <CommandButton command="format.wrapText" icon={WrapText} pressed={align.wrap} label={p('Wrap Text')} />
          </RibbonRow>
          <RibbonRow>
            <CommandButton command="format.alignLeft" icon={AlignLeft} size="icon" pressed={align.horizontal === 'left'} label={p('Align Left')} title={p('Align Left')} />
            <CommandButton command="format.alignCenter" primary icon={AlignCenter} size="icon" pressed={align.horizontal === 'center'} label={p('Center')} title={p('Center')} />
            <CommandButton command="format.alignRight" icon={AlignRight} size="icon" pressed={align.horizontal === 'right'} label={p('Align Right')} title={p('Align Right')} />
            <CommandButton command="format.decreaseIndent" icon={IndentDecrease} size="icon" label={p('Decrease Indent')} title={p('Decrease Indent')} />
            <CommandButton command="format.increaseIndent" icon={IndentIncrease} size="icon" label={p('Increase Indent')} title={p('Increase Indent')} />
            <RibbonMenu icon={TableCellsMerge} label={p('Merge & Center')} testId="sheet-merge">
              {/* Merging keeps only the upper-left value: asked first when other cells hold something, as the grid's menu does. */}
              <CommandItem command="cell.mergeCenter" label={p('Merge & Center')} onRun={mergeAsking} />
              <CommandItem command="cell.mergeAcross" label={p('Merge Across')} onRun={mergeAsking} />
              <CommandItem command="cell.merge" label={p('Merge Cells')} onRun={mergeAsking} />
              <CommandItem command="cell.unmerge" label={p('Unmerge Cells')} />
            </RibbonMenu>
          </RibbonRow>
        </RibbonStack>
      </RibbonGroup>

      <RibbonGroup label={p('Number')} icon={DollarSign}>
        <RibbonStack>
          <RibbonRow>
            <RibbonItem primary>
              <Select size="2xs" width={104} value={info.style.numberFormat ?? 'General'} aria-label={p('Number Format')} onChange={(event) => void run('format.numberFormat', NUMBER_FORMAT_PRESETS[event.target.value] ? { preset: NUMBER_FORMAT_PRESETS[event.target.value] } : { code: event.target.value })} data-testid="sheet-number-format">
                {formats.map((format) => (
                  <option key={format} value={format}>
                    {p(format)}
                  </option>
                ))}
              </Select>
            </RibbonItem>
          </RibbonRow>
          <RibbonRow>
            <CommandButton command="format.accounting" icon={DollarSign} size="icon" label={p('Accounting Number Format')} title={p('Accounting Number Format')} />
            <CommandButton command="format.percent" icon={Percent} size="icon" label={p('Percent Style')} title={p('Percent Style')} />
            <CommandButton command="format.comma" icon={Rows3} size="icon" label={p('Comma Style')} title={p('Comma Style')} />
            <CommandButton command="format.increaseDecimal" icon={DecimalsArrowRight} size="icon" label={p('Increase Decimal')} title={p('Increase Decimal')} />
            <CommandButton command="format.decreaseDecimal" icon={DecimalsArrowLeft} size="icon" label={p('Decrease Decimal')} title={p('Decrease Decimal')} />
          </RibbonRow>
        </RibbonStack>
      </RibbonGroup>

      <RibbonGroup label={p('Styles')} icon={Palette}>
        <RibbonMenu icon={Palette} label={p('Conditional Formatting')} size="large" testId="sheet-cf">
          <CommandItem command="conditionalFormat.apply" params={{ rule: { kind: 'dataBar' } }} label={p('Data Bars')} />
          <CommandItem command="conditionalFormat.apply" params={{ rule: { kind: 'colorScale' } }} label={p('Color Scales')} />
          <CommandItem command="conditionalFormat.apply" params={{ rule: { kind: 'iconSet' } }} label={p('Icon Sets')} />
          <MenuSeparator />
          <CommandItem command="conditionalFormat.clearRules" label={p('Clear Rules')} />
          <CommandItem command="conditionalFormat.manageRules" label={p('Manage Rules')} />
        </RibbonMenu>
        <FormatAsTableMenu info={info} />
        <RibbonMenu icon={TableProperties} label={p('Cell Styles')} size="large">
          {CELL_STYLES.map((name) => (
            <CommandItem key={name} command="style.apply" params={{ name }} label={p(name)} />
          ))}
        </RibbonMenu>
      </RibbonGroup>

      <RibbonGroup label={p('Cells')} icon={Rows3}>
        {/* Insert and Delete: rows and columns with their counts, cells, and the sheet. */}
        <RibbonMenu icon={SquarePlus} label={p('Insert')} size="large" testId="sheet-insert-menu">
          <InsertMenuItems info={info} testId="sheet-insert" />
        </RibbonMenu>
        <RibbonMenu icon={SquareMinus} label={p('Delete')} size="large" testId="sheet-delete-menu">
          <DeleteMenuItems info={info} testId="sheet-delete" sheet />
        </RibbonMenu>
        <RibbonMenu icon={SquareSplitVertical} label={p('Format')} size="large" testId="sheet-format-menu">
          <CommandItem command="row.setHeight" ask label={p('Row Height')} />
          <CommandItem command="row.autofitHeight" label={p('AutoFit Row Height')} />
          <CommandItem command="column.setWidth" ask label={p('Column Width')} />
          <CommandItem command="column.autofitWidth" label={p('AutoFit Column Width')} />
          <MenuSeparator />
          {/* Hide & Unhide: Unhide lists the hidden sheets, as `sheet.unhide` asks with no sheet. */}
          <CommandItem command="sheet.hide" label={p('Hide Sheet')} />
          <MenuItem label={p('Unhide Sheet…')} disabled={!info.tabs.some((tab) => tab.hidden)} onSelect={openUnhideSheets} testId="sheet-format-unhide" />
          <MenuSeparator />
          <CommandItem command="format.cells" label={p('Format Cells')} />
        </RibbonMenu>
        {/* Freeze Panes beside the rows and columns (one click
            from Home); in Single line it is this group's one button in the row. */}
        <FreezeMenu info={info} primary />
      </RibbonGroup>

      <RibbonGroup label={p('Editing')} icon={Search}>
        <RibbonStack>
          <RibbonMenu icon={Sigma} label={p('AutoSum')} testId="sheet-autosum">
            {/* The guess is typed for the person to confirm with Enter; only
                Sum has a key (Cmd+Shift+T, Alt+=: keys.ts). */}
            <CommandItem command="formula.autoSum" params={{ function: 'SUM', enter: false }} label={p('Sum')} />
            <CommandItem command="formula.autoSum" params={{ function: 'AVERAGE', enter: false }} label={p('Average')} shortcut={null} />
            <CommandItem command="formula.autoSum" params={{ function: 'COUNT', enter: false }} label={p('Count Numbers')} shortcut={null} />
            <CommandItem command="formula.autoSum" params={{ function: 'MAX', enter: false }} label={p('Max')} shortcut={null} />
            <CommandItem command="formula.autoSum" params={{ function: 'MIN', enter: false }} label={p('Min')} shortcut={null} />
          </RibbonMenu>
          <RibbonMenu icon={ArrowDownToLine} label={p('Fill')}>
            <CommandItem command="edit.fillDown" label={p('Down')} />
            <CommandItem command="edit.fillRight" label={p('Right')} />
            <CommandItem command="edit.fillUp" label={p('Up')} />
            <CommandItem command="edit.fillLeft" label={p('Left')} />
            <CommandItem command="edit.fillSeries" ask label={p('Series')} />
            <CommandItem command="edit.smartFill" label={p('Smart fill')} />
          </RibbonMenu>
          <RibbonMenu icon={Eraser} label={p('Clear')}>
            <CommandItem command="edit.clearAll" label={p('Clear All')} />
            <CommandItem command="edit.clearFormats" label={p('Clear Formats')} />
            <CommandItem command="edit.clearContents" label={p('Clear Contents')} />
            <CommandItem command="comment.delete" label={p('Clear Comments')} />
            <CommandItem command="edit.clearHyperlinks" label={p('Clear Hyperlinks')} />
          </RibbonMenu>
        </RibbonStack>
        <RibbonStack>
          <SortSplit primary />
          <RibbonMenu icon={Funnel} label={p('Filter')} testId="sheet-home-filter">
            <CommandItem command="data.filter" label={p('Filter')} shortcut="Cmd+Shift+L" />
            <CommandItem command="data.clearFilter" label={p('Clear')} />
            <CommandItem command="data.reapply" label={p('Reapply')} />
          </RibbonMenu>
          <RibbonMenu icon={Search} label={p('Find & Select')}>
            <CommandItem command="edit.find" ask label={p('Find')} />
            <CommandItem command="edit.replace" ask label={p('Replace')} />
            <CommandItem command="edit.goTo" ask label={p('Go To')} />
            <CommandItem command="edit.goToSpecial" ask label={p('Go To Special')} />
            {/* Within the sheet or the workbook, by rows or columns, in formulas or values, whole cells (FindOptions.tsx). */}
            <CommandItem command="edit.findOptions" ask label={t('findOptionsRow')} />
          </RibbonMenu>
        </RibbonStack>
      </RibbonGroup>
    </>
  )
}

/**
 * Home's Sort: the button sorts the active cell's column ascending at once; its arrow
 * offers Ascending, Descending and Custom Sort.
 */
function SortSplit(_: { primary?: boolean }) {
  const { run, enabled, phrase: p, t } = useKitEditor()
  const readOnly = useReadOnly()
  const sort = (command: string) => void run(command, {}).finally(backToGrid)
  return (
    <RibbonSplit primary>
      <RibbonButton icon={ArrowDownWideNarrow} label={p('Sort')} primary disabled={readOnly || !enabled('data.sortAscending')} onClick={() => sort('data.sortAscending')} data-testid="sheet-sort-apply" />
      <MenuButton trigger={({ toggle, open }) => <RibbonSplitArrow label={t('sortChoices')} open={open} primary disabled={readOnly} onClick={toggle} data-testid="sheet-sort" />}>
        <CommandItem command="data.sortAscending" label={p('Sort A to Z')} />
        <CommandItem command="data.sortDescending" label={p('Sort Z to A')} />
        {/* The engine answers the range and the header guess, then the kit's dialog opens (SortDialog.tsx). */}
        <MenuItem label={p('Custom Sort')} disabled={readOnly || !enabled('data.sort')} onSelect={() => void run('data.sort', {})} testId="sheet-sort-custom" />
      </MenuButton>
    </RibbonSplit>
  )
}
