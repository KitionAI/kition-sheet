import { useEffect, useState } from 'react'
import { clipboardItems, CommandItem, ContextMenu, MenuItem, MenuSeparator, SubMenu, useKitEditor, useReadOnly, type ContextMenuPoint } from '@kition/sdk/editor'
import { MenuCountItem } from '@kition/tessera/ui'
import { backToGrid, type SheetInfo } from './sheet'
import { askConfirm } from './SheetDialogs'

/** The most rows and columns one insert adds (the count box takes no more, as the case sheets ask). */
export const MAX_INSERT_ROWS = 1000
export const MAX_INSERT_COLS = 100

/** What the insert and delete menus can do with the selection, and whether they may. */
function useLines(info: SheetInfo) {
  const { run, enabled, t } = useKitEditor()
  const readOnly = useReadOnly()
  const { lines } = info
  const all = lines.wholeRows && lines.wholeCols
  // Inserting and deleting are greyed while a cell is typed, and rows and columns with the whole sheet selected.
  const blocked = readOnly || info.editing
  const go = (command: string, params: Record<string, unknown>) => {
    void run(command, params).finally(backToGrid)
  }
  return {
    t,
    lines,
    rowsOff: blocked || all || !enabled('row.insert'),
    colsOff: blocked || all || !enabled('column.insert'),
    deleteRowsOff: blocked || all || !enabled('row.delete'),
    deleteColsOff: blocked || all || !enabled('column.delete'),
    cellsOff: blocked || all || !enabled('cell.insert'),
    deleteCellsOff: blocked || all || !enabled('cell.delete'),
    sheetOff: readOnly || info.editing || !enabled('sheet.insert'),
    insertRows: (count: number, below: boolean) => go('row.insert', below ? { count, below } : { count }),
    insertColumns: (count: number, right: boolean) => go('column.insert', right ? { count, right } : { count }),
    deleteRows: () => go('row.delete', {}),
    deleteColumns: () => go('column.delete', {}),
    insertCells: (shift: 'right' | 'down') => go('cell.insert', { shift }),
    deleteCells: (shift: 'left' | 'up') => go('cell.delete', { shift }),
    insertSheet: () => go('sheet.insert', {}),
  }
}

/**
 * The four count rows (向上插入 [1] 行): rows above and below, columns left and right. A press on
 * the row but its box, or Enter in the box, runs it with the count shown (digits only, at most
 * `MAX_INSERT_ROWS` or `MAX_INSERT_COLS`); empty or 0, the row does nothing.
 */
function LineCountItems({ info, testId, rows = true, cols = true }: { info: SheetInfo; testId: string; rows?: boolean; cols?: boolean }) {
  const l = useLines(info)
  const { t } = l
  return (
    <>
      {rows ? (
        <>
          <MenuCountItem key={`a${l.lines.rows}`} before={t('insertAbove')} after={t('insertAboveAfter')} defaultValue={l.lines.rows} max={MAX_INSERT_ROWS} disabled={l.rowsOff} onSelect={(n) => l.insertRows(n, false)} testId={`${testId}-rows-above`} />
          <MenuCountItem key={`b${l.lines.rows}`} before={t('insertBelow')} after={t('insertBelowAfter')} defaultValue={l.lines.rows} max={MAX_INSERT_ROWS} disabled={l.rowsOff} onSelect={(n) => l.insertRows(n, true)} testId={`${testId}-rows-below`} />
        </>
      ) : null}
      {cols ? (
        <>
          <MenuCountItem key={`l${l.lines.cols}`} before={t('insertLeft')} after={t('insertLeftAfter')} defaultValue={l.lines.cols} max={MAX_INSERT_COLS} disabled={l.colsOff} onSelect={(n) => l.insertColumns(n, false)} testId={`${testId}-cols-left`} />
          <MenuCountItem key={`r${l.lines.cols}`} before={t('insertRight')} after={t('insertRightAfter')} defaultValue={l.lines.cols} max={MAX_INSERT_COLS} disabled={l.colsOff} onSelect={(n) => l.insertColumns(n, true)} testId={`${testId}-cols-right`} />
        </>
      ) : null}
    </>
  )
}

/**
 * Home › Insert, as the case sheets list it: rows above and below, columns left and right (each
 * with its count, the selection's rows or columns at first), cells shifted right or down, a sheet.
 */
export function InsertMenuItems({ info, testId }: { info: SheetInfo; testId: string }) {
  const l = useLines(info)
  return (
    <>
      <LineCountItems info={info} testId={testId} />
      <MenuItem label={l.t('insertCellsRight')} disabled={l.cellsOff} onSelect={() => l.insertCells('right')} testId={`${testId}-cells-right`} />
      <MenuItem label={l.t('insertCellsDown')} disabled={l.cellsOff} onSelect={() => l.insertCells('down')} testId={`${testId}-cells-down`} />
      <MenuItem label={l.t('insertSheetItem')} disabled={l.sheetOff} onSelect={l.insertSheet} testId={`${testId}-sheet`} />
    </>
  )
}

/** Home › Delete: cells shifted left or up, the selected rows, the selected columns, and the sheet. */
export function DeleteMenuItems({ info, testId, sheet = false }: { info: SheetInfo; testId: string; sheet?: boolean }) {
  const l = useLines(info)
  return (
    <>
      <MenuItem label={l.t('deleteCellsLeft')} disabled={l.deleteCellsOff} onSelect={() => l.deleteCells('left')} testId={`${testId}-cells-left`} />
      <MenuItem label={l.t('deleteCellsUp')} disabled={l.deleteCellsOff} onSelect={() => l.deleteCells('up')} testId={`${testId}-cells-up`} />
      <MenuItem label={l.t('deleteRowsItem')} disabled={l.deleteRowsOff} onSelect={l.deleteRows} testId={`${testId}-rows`} />
      <MenuItem label={l.t('deleteColsItem')} disabled={l.deleteColsOff} onSelect={l.deleteColumns} testId={`${testId}-cols`} />
      {sheet ? <CommandItem command="sheet.delete" label={l.t('deleteSheetItem')} /> : null}
    </>
  )
}

type GridMenuState = { at: ContextMenuPoint; target: 'cell' | 'rows' | 'cols' | 'all' }
let openMenu: (state: GridMenuState | null) => void = () => undefined

/** Opens the grid's right-click menu for what the engine says was pressed (`editor.contextMenu`). */
export const showGridMenu = (state: GridMenuState | null) => openMenu(state)

/**
 * The grid's right-click menus (read-only, Copy and Select All only): a cell's (cut, copy, paste, Paste Special; Delete
 * and Insert submenus; Clear Contents with all, formats, contents, comments and links; Sort;
 * Merge and Unmerge; Insert Comment, Hyperlink, Format Cells), a row heading's (delete, hide,
 * unhide, rows above and below with their counts, row height) and a column heading's (the same
 * for columns).
 */
export function GridMenu({ info, onClipboard, onPasteSpecial, pasteSpecialOff }: { info: SheetInfo; onClipboard: (action: 'cut' | 'copy' | 'paste') => void; onPasteSpecial: () => void; pasteSpecialOff: boolean }) {
  const { t, enabled, run, ask } = useKitEditor()
  const readOnly = useReadOnly()
  const [menu, setMenu] = useState<GridMenuState | null>(null)
  useEffect(() => {
    openMenu = setMenu
    return () => {
      openMenu = () => undefined
    }
  }, [])
  useEffect(() => {
    if (!menu) return undefined
    const onBlur = () => setMenu(null)
    window.addEventListener('blur', onBlur)
    return () => window.removeEventListener('blur', onBlur)
  }, [menu])
  const l = useLines(info)
  const close = () => {
    setMenu(null)
    backToGrid()
  }
  // The shared Cut, Copy and Paste first (KitCommon CM-S4), through the system clipboard the grid
  // writes and reads itself; Delete is the menu's own (cells, rows or columns, below).
  const clipboard = (
    <>
      {clipboardItems({
        cut: { onSelect: () => onClipboard('cut'), disabled: !enabled('edit.cut') },
        copy: { onSelect: () => onClipboard('copy'), disabled: !enabled('edit.copy') },
        paste: { onSelect: () => onClipboard('paste'), disabled: !enabled('edit.paste') },
        delete: false,
      })}
      {menu?.target === 'cell' || menu?.target === 'all' ? (
        <>
          <MenuItem label={t('pasteSpecialItem')} disabled={pasteSpecialOff} onSelect={onPasteSpecial} testId="sheet-grid-menu-paste-special" />
          <MenuSeparator />
        </>
      ) : null}
    </>
  )
  const rows = menu?.target === 'rows'
  const go = (command: string, params: Record<string, unknown> = {}) => void run(command, params).finally(backToGrid)
  // Merging keeps only the upper-left value: asked first when other cells hold something.
  const merge = () => {
    const filled = info.stats?.count ?? 0
    if (filled > 1) askConfirm({ title: t('mergeTitle'), message: t('mergeConfirm'), testId: 'sheet-merge-confirm', onOk: () => go('cell.merge') })
    else go('cell.merge')
  }
  // A workbook open read-only (a viewer): only what reads, Copy and Select All, on a cell, a
  // heading or the corner alike; none of the rows that edit, not even greyed. A person who may
  // comment also gets New Comment on a cell's menu (the comments panel's new thread on the
  // selection), as an editor does.
  if (readOnly) {
    const comment = (menu?.target === 'cell' || menu?.target === 'all') && enabled('comment.add')
    return (
      <ContextMenu at={menu?.at ?? null} onClose={close} label={t('gridMenu')} testId="sheet-grid-menu">
        {menu ? (
          <>
            {clipboardItems({ cut: false, copy: { onSelect: () => onClipboard('copy'), disabled: !enabled('edit.copy') }, paste: false, delete: false })}
            <CommandItem command="edit.selectAll" />
            {comment ? (
              <>
                <MenuSeparator />
                <MenuItem label={t('commonNewComment')} onSelect={() => void run('comment.add')} testId="sheet-grid-menu-comment" />
              </>
            ) : null}
          </>
        ) : null}
      </ContextMenu>
    )
  }
  return (
    <ContextMenu at={menu?.at ?? null} onClose={close} label={t('gridMenu')} testId="sheet-grid-menu">
      {menu?.target === 'cell' || menu?.target === 'all' ? (
        <>
          {clipboard}
          <SubMenu label={t('deleteMenu')} path="Grid/Delete" testId="sheet-grid-menu-delete">
            <DeleteMenuItems info={info} testId="sheet-grid-delete" />
          </SubMenu>
          <SubMenu label={t('insertMenu')} path="Grid/Insert" testId="sheet-grid-menu-insert">
            {/* The cells first, then the rows and columns. */}
            <MenuItem label={t('insertCellsRight')} disabled={l.cellsOff} onSelect={() => l.insertCells('right')} testId="sheet-grid-insert-cells-right" />
            <MenuItem label={t('insertCellsDown')} disabled={l.cellsOff} onSelect={() => l.insertCells('down')} testId="sheet-grid-insert-cells-down" />
            <LineCountItems info={info} testId="sheet-grid-insert" />
            <MenuSeparator />
            <MenuItem label={t('insertSheetItem')} disabled={l.sheetOff} onSelect={l.insertSheet} testId="sheet-grid-insert-sheet" />
          </SubMenu>
          <MenuSeparator />
          <SubMenu label={t('clearMenu')} path="Grid/Clear" testId="sheet-grid-menu-clear">
            <MenuItem label={t('clearAllItem')} disabled={!enabled('edit.clearAll')} onSelect={() => go('edit.clearAll')} testId="sheet-grid-clear-all" />
            <MenuItem label={t('clearFormatsItem')} disabled={!enabled('edit.clearFormats')} onSelect={() => go('edit.clearFormats')} testId="sheet-grid-clear-formats" />
            <MenuItem label={t('clearContentsItem')} disabled={!enabled('edit.clearContents')} onSelect={() => go('edit.clearContents')} testId="sheet-grid-clear-contents" />
            <MenuItem label={t('clearCommentsItem')} disabled={!enabled('comment.delete')} onSelect={() => go('comment.delete')} testId="sheet-grid-clear-comments" />
            <MenuItem label={t('clearLinksItem')} disabled={!enabled('edit.clearHyperlinks')} onSelect={() => go('edit.clearHyperlinks')} testId="sheet-grid-clear-links" />
          </SubMenu>
          <SubMenu label={t('sortMenu')} path="Grid/Sort" testId="sheet-grid-menu-sort">
            <MenuItem label={t('sortAscendingItem')} disabled={!enabled('data.sortAscending')} onSelect={() => go('data.sortAscending')} testId="sheet-grid-sort-ascending" />
            <MenuItem label={t('sortDescendingItem')} disabled={!enabled('data.sortDescending')} onSelect={() => go('data.sortDescending')} testId="sheet-grid-sort-descending" />
            {/* Custom Sort (Sort ▸ 自定义排序): the kit's dialog, its range the engine's (SortDialog.tsx). */}
            <MenuItem label={t('sortCustomItem')} disabled={!enabled('data.sort')} onSelect={() => void run('data.sort', {})} testId="sheet-grid-sort-custom" />
          </SubMenu>
          <MenuItem label={t('mergeCellsItem')} disabled={!enabled('cell.merge')} onSelect={merge} testId="sheet-grid-menu-merge" />
          <MenuItem label={t('unmergeCellsItem')} disabled={!enabled('cell.unmerge')} onSelect={() => go('cell.unmerge')} testId="sheet-grid-menu-unmerge" />
          <MenuSeparator />
          {/* New Comment opens the comments panel's new thread on the selection (the frame's, CM-C7); a note is the cell's own. */}
          <MenuItem label={t('commonNewComment')} disabled={!enabled('comment.add')} onSelect={() => void run('comment.add')} testId="sheet-grid-menu-comment" />
          <MenuItem label={t('insertNoteItem')} disabled={!enabled('comment.addNote')} onSelect={() => ask('comment.addNote')} testId="sheet-grid-menu-note" />
          {/* A checkbox cell holds no link (greyed). */}
          <MenuItem label={t('linkItem')} disabled={info.checkbox || !enabled('link.insert')} onSelect={() => go('link.insert')} testId="sheet-grid-menu-link" />
          <CommandItem command="format.set" label={t('formatCellsItem')} />
        </>
      ) : null}
      {menu?.target === 'rows' || menu?.target === 'cols' ? (
        <>
          {clipboard}
          <MenuItem label={t('deleteMenu')} disabled={rows ? l.deleteRowsOff : l.deleteColsOff} onSelect={rows ? l.deleteRows : l.deleteColumns} testId="sheet-grid-menu-delete" />
          <CommandItem command={rows ? 'row.hide' : 'column.hide'} label={t('hideLines')} />
          <CommandItem command={rows ? 'row.show' : 'column.show'} label={t('unhideLines')} />
          <LineCountItems info={info} testId="sheet-grid-insert" rows={rows} cols={!rows} />
          <CommandItem command={rows ? 'row.setHeight' : 'column.setWidth'} ask label={t(rows ? 'rowHeightItem' : 'columnWidthItem')} />
          <MenuSeparator />
          <CommandItem command="edit.clearContents" label={t('clearContents')} />
          <CommandItem command="format.set" label={t('formatCellsItem')} />
        </>
      ) : null}
    </ContextMenu>
  )
}
