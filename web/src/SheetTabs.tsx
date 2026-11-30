import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from 'react'
import {
  ChevronLeftIcon as ChevronLeft,
  ChevronRightIcon as ChevronRight,
  EyeOffIcon as EyeOff,
  ListIcon as List,
  LockIcon as Lock,
  PlusIcon as Plus,
} from '@kition/tessera/icons/react'
import { ColorGrid, ContextMenu, IconButton, MenuItem, MenuSeparator, SubMenu, toast, useKitEditor, useReadOnly, type ContextMenuPoint } from '@kition/sdk/editor'
import { RibbonSplitArrow, Tabs, type TabItem } from '@kition/tessera/ui'
import type { SheetInfo } from './sheet'
import { askDeleteSheet } from './SheetDialogs'
import { backToGrid } from './sheet'

/** How far above or below the tabs a dragged tab can still be dropped. */
const DROP_SLACK = 12
/** How far one press of a scroll button moves the tabs. */
const SCROLL_STEP = 160

/** ASCII letters folded to lower case, as sheet names compare (the engine's rule). */
const folded = (name: string) => name.replace(/[A-Z]/g, (letter) => letter.toLowerCase())

/**
 * Why `name` cannot be sheet `from`'s new name (a key of the editor's strings), or null: blank
 * (spaces only too), a character a sheet name cannot hold, an apostrophe at either end, the
 * reserved "History", or another sheet's name. The engine checks the same; this says it in the
 * editor's words before the name is sent.
 */
export function sheetNameProblem(name: string, from: string, names: readonly string[]): string | null {
  const text = name.trim()
  if (!text) return 'sheetNameEmpty'
  if (/[:\\/?*[\]]/.test(text)) return 'sheetNameInvalid'
  if (text.startsWith("'") || text.endsWith("'")) return 'sheetNameApostrophe'
  if (folded(text) === 'history') return 'sheetNameReserved'
  if (names.some((other) => other !== from && folded(other) === folded(text))) return 'sheetNameTaken'
  return null
}

/** Whether the keyboard is in a tab's rename field (an Enter or Escape there ended the rename, not a click elsewhere). */
const inRenameField = () => document.activeElement?.closest('.kui-tabs-rename') != null

/**
 * The workbook's sheets under the grid: the sheet list and New Sheet at
 * the left, then the tabs (Tessera's Tabs), which scroll. A click shows a sheet; a tab is dragged
 * to move its sheet (a copy follows the pointer and a mark shows where it lands, the other tabs
 * staying put; Escape, leaving the window, or a drop away from the tabs leaves it where it was); a
 * double-click or F2 renames it; the active tab's arrow and any tab's right-click open the sheet
 * menu (New Sheet before or after it, Rename, Move Left/Right, Create a Copy, which opens the
 * copy's name to edit, Tab Color, Hide, Delete after asking). The sheet list shows each sheet's
 * colour and greys a hidden sheet, with its Unhide button. A viewer chooses sheets and nothing else.
 */
export function SheetTabs({ info }: { info: SheetInfo }) {
  const { run, t } = useKitEditor()
  const readOnly = useReadOnly()
  const [renaming, setRenaming] = useState<string | null>(null)
  const [menu, setMenu] = useState<{ sheet: string; at: ContextMenuPoint } | null>(null)
  const [list, setList] = useState<ContextMenuPoint | null>(null)
  const bar = useRef<HTMLDivElement>(null)
  /** The row of tabs that scrolls (Tessera's tab list). */
  const strip = () => bar.current?.querySelector<HTMLElement>('.kui-tabs-list') ?? null

  const tabs = info.tabs
  const visible = tabs.filter((tab) => !tab.hidden)
  const names = tabs.map((tab) => tab.name)
  const indexOf = (sheet: string) => tabs.findIndex((tab) => tab.name === sheet)
  const activate = (sheet: string) => {
    if (sheet !== info.sheet) void run('sheet.activate', { sheet })
  }

  const startRename = (sheet: string) => {
    if (!readOnly) setRenaming(sheet)
  }
  const nameCheck = (sheet: string, text: string) =>
    // A refused name is said in a toast (onRenameRefused, onRename's `refused`), not under the field.
    text.trim() !== sheet && sheetNameProblem(text, sheet, names) ? true : null
  /**
   * The rename's end. Enter on a name the sheet can take, or a click elsewhere, keeps what was
   * typed (the same name, or one only spaced differently, changes nothing); Escape, or a click
   * elsewhere on a name it cannot take (said in a toast), puts the old name back. After a key the
   * keyboard goes back to the grid.
   */
  const endRename = (sheet: string, text: string | null, refused?: { text: string }) => {
    const byKey = inRenameField()
    setRenaming(null)
    if (byKey) {
      backToGrid()
      // The field gives up the keyboard now, before it is removed. A rename ended by dragging the
      // field waits in Tessera's Tabs for the field's blur, and WebKit sends none to a removed
      // field: the next rename of that sheet would then ignore its Enter (gate-sheet-ui UI-C38).
      ;(document.activeElement as HTMLElement | null)?.blur()
    }
    if (text == null) {
      const problem = refused ? sheetNameProblem(refused.text, sheet, names) : null
      if (problem) toast('error', t(problem))
      return
    }
    const to = text.trim()
    if (to !== sheet && !sheetNameProblem(text, sheet, names)) void run('sheet.rename', { sheet, name: to })
  }
  /** Copies a sheet right after itself; the copy shows with its name open to edit (Enter keeps it). */
  const copySheet = async (sheet: string) => {
    const answer = await run('sheet.move', { sheet, to: indexOf(sheet) + 1, copy: true })
    let copy: unknown = null
    try {
      copy = answer ? (JSON.parse(answer) as { name?: unknown }).name : null
    } catch {
      copy = null
    }
    if (typeof copy === 'string') startRename(copy)
  }

  /**
   * A tab dropped at `index` among the other visible tabs: its sheet moves there in the sheets'
   * real order (`sheet.move`'s `to`), hidden sheets included (it lands right before the visible
   * tab it was dropped before, or right after the last one).
   */
  const reorder = (sheet: string, index: number) => {
    const others = visible.filter((tab) => tab.name !== sheet)
    const rest = names.filter((name) => name !== sheet)
    const before = others[index]
    const to = before ? rest.indexOf(before.name) : rest.indexOf(others[others.length - 1]?.name ?? '') + 1
    if (to >= 0) void run('sheet.move', { sheet, to })
  }

  const openMenu = (sheet: string, at: ContextMenuPoint) => {
    setList(null)
    setMenu({ sheet, at })
  }

  // The window losing the focus (another browser tab, another window) closes the sheet menu and
  // the sheet list, changing nothing.
  const menusOpen = menu != null || list != null
  useEffect(() => {
    if (!menusOpen) return undefined
    const onBlur = () => {
      setMenu(null)
      setList(null)
    }
    window.addEventListener('blur', onBlur)
    return () => window.removeEventListener('blur', onBlur)
  }, [menusOpen])

  // The sheet menu and the sheet list open above the tab bar, never over the tabs: the tabs stay
  // there to click (a click on another tab closes the menu and shows that sheet).
  useLayoutEffect(() => {
    const top = bar.current?.getBoundingClientRect().top
    const lift = (testId: string, at: ContextMenuPoint | null, set: (at: ContextMenuPoint) => void) => {
      const element = bar.current?.ownerDocument.querySelector<HTMLElement>(`[data-testid="${testId}"]`)
      if (!at || top == null || !element) return
      const y = Math.max(4, top - element.offsetHeight - 2)
      if (at.y !== y) set({ x: at.x, y })
    }
    lift('sheet-menu', menu?.at ?? null, (at) => setMenu((open) => (open ? { ...open, at } : open)))
    lift('sheet-list', list, setList)
  }, [menu, list])

  const items: TabItem[] = visible.map((tab) => ({
    key: tab.name,
    text: tab.name,
    title: tab.name,
    label: (
      <>
        {tab.protected ? (
          <span className="sheet-tab-lock" role="img" aria-label={t('sheetLocked')} title={t('sheetLocked')} data-testid={`sheet-lock-${tab.name}`}>
            <Lock size={12} aria-hidden="true" />
          </span>
        ) : null}
        <span className="sheet-tab-name">{tab.name}</span>
      </>
    ),
    testId: `sheet-tab-${tab.name}`,
    // Every tab in its own box (`span.kui-tabs-item.sheet-tab`), the open one with its menu arrow;
    // a tab colour is a band along the tab's foot (app.css), kept while the tab is renamed.
    className: 'sheet-tab',
    style: tab.color ? ({ '--sheet-tab-color': tab.color } as CSSProperties) : undefined,
    data: { color: tab.color ?? undefined },
    action:
      tab.name === info.sheet ? (
        <RibbonSplitArrow
          label={t('sheetMenu')}
          onClick={(event) => {
            event.stopPropagation()
            const box = event.currentTarget.getBoundingClientRect()
            openMenu(tab.name, { x: box.left, y: box.top })
          }}
          data-testid="sheet-menu-arrow"
        />
      ) : undefined,
  }))

  const menuSheet = menu ? tabs.find((tab) => tab.name === menu.sheet) ?? null : null
  const menuIndex = menuSheet ? indexOf(menuSheet.name) : -1
  // Move Left and Move Right go by the sheets' real order, hidden sheets included: a move can
  // pass a hidden sheet.
  const left = menuIndex > 0
  const right = menuIndex >= 0 && menuIndex < tabs.length - 1
  const canDrag = !readOnly && visible.length > 1

  return (
    <div ref={bar} className="sheet-tabs" data-testid="sheet-tabs">
      <IconButton
        icon={List}
        label={t('sheetList')}
        onClick={(event) => {
          const box = event.currentTarget.getBoundingClientRect()
          setMenu(null)
          setList({ x: box.left, y: box.top })
        }}
        data-testid="sheet-list-button"
      />
      {/* New Sheet adds a sheet after the last one. */}
      <IconButton icon={Plus} label={t('addSheet')} disabled={readOnly} onClick={() => void run('sheet.insert', { before: tabs.length })} data-testid="sheet-add" />
      <Tabs
        size="2xs"
        label={t('sheetTabs')}
        items={items}
        activeKey={info.sheet}
        onChange={activate}
        keepActiveInView
        wheelScroll
        // A press without a drag shows its sheet on the click; a drag moves it, never shows it.
        onReorder={canDrag ? reorder : undefined}
        dragPreview="mark"
        dragScroll
        // A drop away from the tabs (12 px above or below them, or past the strip's ends: New
        // Sheet takes none) leaves the sheet where it was; the strip's empty end is the last place.
        dropBand={{ block: DROP_SLACK, inlineFrom: 'row' }}
        onContextMenu={(sheet, event) => {
          // A viewer gets no sheet menu, and the right-click changes nothing.
          if (readOnly) return
          activate(sheet)
          const box = (event.currentTarget as HTMLElement).getBoundingClientRect()
          openMenu(sheet, 'clientX' in event ? { x: event.clientX, y: event.clientY } : { x: box.left, y: box.top })
        }}
        renaming={renaming}
        onRenameRequest={readOnly ? undefined : startRename}
        onRename={endRename}
        renameCheck={nameCheck}
        onRenameRefused={(_sheet, text) => {
          const problem = sheetNameProblem(text, _sheet, names)
          if (problem) toast('error', t(problem))
        }}
        renameKeepsTab
        renameMaxLength={31}
        renameGrow
        renameDrag
        renameFocus="none"
        renameLabel={t('renameSheet')}
        renameTestId="sheet-rename"
        testId="sheet-strip"
        listTestId="sheet-strip-list"
      />
      <IconButton icon={ChevronLeft} label={t('sheetScrollLeft')} onClick={() => strip()?.scrollBy({ left: -SCROLL_STEP })} data-testid="sheet-scroll-left" />
      <IconButton icon={ChevronRight} label={t('sheetScrollRight')} onClick={() => strip()?.scrollBy({ left: SCROLL_STEP })} data-testid="sheet-scroll-right" />

      {/* The sheet list: every sheet in order, the current one checked, a tab colour as a bar at the
          row's start, and a hidden sheet greyed with its Unhide button (which leaves the sheet in
          view where it is, and the list open). A row only chooses its sheet. */}
      <ContextMenu at={list} onClose={() => setList(null)} label={t('sheetList')} testId="sheet-list">
        <div className="sheet-list">
          {tabs.map((tab) => (
            <div key={tab.name} className="sheet-list-row" data-hidden={tab.hidden || undefined}>
              <span className="sheet-list-color" style={tab.color ? { background: tab.color } : undefined} data-color={tab.color ?? undefined} data-testid={`sheet-list-color-${tab.name}`} />
              <MenuItem
                label={tab.name}
                shortcut={tab.hidden ? t('sheetHidden') : null}
                checked={tab.name === info.sheet}
                disabled={tab.hidden}
                onSelect={() => activate(tab.name)}
                testId={`sheet-list-item-${tab.name}`}
              />
              {tab.hidden ? (
                <IconButton
                  icon={EyeOff}
                  label={t('unhideSheet')}
                  className="sheet-list-unhide"
                  onClick={(event) => {
                    event.stopPropagation()
                    if (!readOnly) void run('sheet.unhide', { sheet: tab.name, activate: false })
                  }}
                  data-testid={`sheet-list-unhide-${tab.name}`}
                />
              ) : null}
            </div>
          ))}
        </div>
      </ContextMenu>

      <ContextMenu at={menu?.at ?? null} onClose={() => setMenu(null)} label={t('sheetMenu')} testId="sheet-menu">
        {menuSheet ? (
          <>
            {readOnly ? (
              <MenuItem label={t('addSheet')} disabled onSelect={() => undefined} testId="sheet-menu-insert" />
            ) : (
              <SubMenu label={t('addSheet')} path="Sheet Tab/New Sheet" testId="sheet-menu-insert">
                <MenuItem label={t('insertSheetBefore')} onSelect={() => void run('sheet.insert', { before: menuIndex })} testId="sheet-menu-insert-before" />
                <MenuItem label={t('insertSheetAfter')} onSelect={() => void run('sheet.insert', { before: menuIndex + 1 })} testId="sheet-menu-insert-after" />
              </SubMenu>
            )}
            <MenuItem label={t('renameSheet')} disabled={readOnly} onSelect={() => startRename(menuSheet.name)} testId="sheet-menu-rename" />
            {readOnly || (!left && !right) ? (
              <MenuItem label={t('moveSheet')} disabled onSelect={() => undefined} testId="sheet-menu-move" />
            ) : (
              <SubMenu label={t('moveSheet')} path="Sheet Tab/Move" testId="sheet-menu-move">
                {left ? <MenuItem label={t('moveSheetLeft')} onSelect={() => void run('sheet.move', { sheet: menuSheet.name, to: menuIndex - 1 })} testId="sheet-menu-move-left" /> : null}
                {right ? <MenuItem label={t('moveSheetRight')} onSelect={() => void run('sheet.move', { sheet: menuSheet.name, to: menuIndex + 1 })} testId="sheet-menu-move-right" /> : null}
              </SubMenu>
            )}
            <MenuItem label={t('copySheet')} disabled={readOnly} onSelect={() => void copySheet(menuSheet.name)} testId="sheet-menu-copy" />
            {readOnly ? (
              <MenuItem label={t('tabColor')} disabled onSelect={() => undefined} testId="sheet-menu-color" />
            ) : (
              // No Fill as a bar on top, then ten columns of five colours; a pick takes effect at once.
              <SubMenu label={t('tabColor')} path="Sheet Tab/Tab Color" testId="sheet-menu-color">
                <MenuItem label={t('noTabColor')} onSelect={() => void run('sheet.tabColor', { sheet: menuSheet.name, color: 'none' })} testId="sheet-menu-no-color" />
                <ColorGrid onPick={(color) => void run('sheet.tabColor', { sheet: menuSheet.name, color })} testId="sheet-menu-colors" />
              </SubMenu>
            )}
            {readOnly || visible.length > 1 ? (
              <MenuItem label={t('hideSheet')} disabled={readOnly} onSelect={() => void run('sheet.hide', { sheet: menuSheet.name })} testId="sheet-menu-hide" />
            ) : (
              // With one sheet showing, Hide is greyed and says why.
              <span className="sheet-menu-hint" title={t('hideNeedsTwo')} data-testid="sheet-menu-hide-hint">
                <MenuItem label={t('hideSheet')} disabled onSelect={() => undefined} testId="sheet-menu-hide" />
              </span>
            )}
            <MenuSeparator />
            {/* Delete asks first; the workbook's only sheet cannot go. */}
            <MenuItem label={t('deleteSheet')} disabled={readOnly || tabs.length < 2} onSelect={() => askDeleteSheet(menuSheet.name)} testId="sheet-menu-delete" />
          </>
        ) : null}
      </ContextMenu>
    </div>
  )
}
