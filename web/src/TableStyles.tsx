import { useEffect, useState, type CSSProperties, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent as ReactMouseEvent } from 'react'
import { Button, Checkbox, ContextMenu, MenuItem, Modal, ModalBody, ModalContent, ModalFooter, ModalHeader, ModalTitle, RibbonButton, RibbonGroup, RibbonMenu, RibbonStack, TextInput, toast, useEngineQuery, useKitEditor, type ContextMenuPoint } from '@kition/base/editor'
import { Gallery as StyleGrid, ListBox, RadioGroup, Radio } from '@kition/tessera/ui'
import { CheckIcon as Check, StarIcon as Star, Table2Icon as Table2, TablePropertiesIcon as TableProperties } from '@kition/tessera/icons/react'
import { backToGrid, cellParts, columnLetters, type SheetInfo } from './sheet'
import { askConfirm } from './SheetDialogs'
import { DialogColor } from './FontControls'

/** A thumbnail cell: fill, text, then the top, bottom, left and right lines (`#RRGGBB` or null). */
type PreviewCell = [string | null, string | null, string | null, string | null, string | null, string | null]
type Preview = PreviewCell[][]
/** A colour of a table part: a colour object as `table.styles` reads it, or `#RRGGBB` picked here. */
type PartColor = string | { rgb?: string; theme?: string; mods?: unknown[]; auto?: boolean }
/** A table part's format: `table.newStyle` takes its colours as colour objects ([`toObjects`]). */
type Part = { fill?: PartColor; color?: PartColor; bold?: boolean; italic?: boolean; border?: PartColor; lines?: PartColor; size?: number }
/** The `#RRGGBB` a part colour shows as, where it has one. */
const shown = (color: PartColor | undefined): string | undefined => (typeof color === 'string' ? color : color?.rgb)
/** The parts with every colour a colour object, as `table.newStyle` takes them. */
const toObjects = (parts: Parts): Parts =>
  Object.fromEntries(
    Object.entries(parts).map(([kind, part]) => [
      kind,
      Object.fromEntries(Object.entries(part).map(([key, value]) => [key, typeof value === 'string' ? { rgb: value } : value])) as Part,
    ]),
  )
type Parts = Record<string, Part>
/** The gallery, as `table.styles` answers it. */
type Gallery = {
  slot: number
  colors: string[]
  groups: Array<{ id: string; styles: Array<{ name: string; preview: Preview }> }>
  custom: Array<{ name: string; preview: Preview; elements: Parts }>
  default: string
  current: string | null
  table: string | null
  range: string | null
}

/** A style's cell in the gallery (its thumbnail inside a 1 px frame and 3 px of padding). */
const STYLE_CELL = { width: 68, height: 48 }

/** A style's thumbnail: a header and four banded rows, five columns, drawn from its preview. */
export function Thumbnail({ preview }: { preview: Preview }) {
  return (
    <span className="sheet-table-thumb" aria-hidden="true">
      {preview.flatMap((row, r) =>
        row.map(([fill, text, top, bottom, left, right], c) => {
          const style: CSSProperties = {
            background: fill ?? '#FFFFFF',
            borderTopColor: top ?? 'transparent',
            borderBottomColor: bottom ?? 'transparent',
            borderLeftColor: left ?? 'transparent',
            borderRightColor: right ?? 'transparent',
          }
          return (
            <span key={`${r}-${c}`} style={style}>
              <i style={{ background: text ?? '#404040' }} />
            </span>
          )
        }),
      )}
    </span>
  )
}

// ———— dialogs opened from the gallery and the Table Design tab ————

type Dialog =
  | { kind: 'format'; style: string; range: string }
  | { kind: 'new'; replace?: string; name: string; parts: Parts; isDefault: boolean }
  | { kind: 'resize'; range: string }
  | null
let current: Dialog = null
const listeners = new Set<(dialog: Dialog) => void>()
const show = (dialog: Dialog) => {
  current = dialog
  for (const listener of listeners) listener(dialog)
}
/** Format as Table's dialog (套用表格样式): the range, and only the look or a table. */
export const openFormatAsTable = (style: string, range: string) => show({ kind: 'format', style, range })
/** New Table Style (or Modify, with the style's name and parts). */
export const openNewTableStyle = (from?: { name: string; parts: Parts; isDefault: boolean }) =>
  show(from ? { kind: 'new', replace: from.name, name: from.name, parts: from.parts, isDefault: from.isDefault } : { kind: 'new', name: '', parts: {}, isDefault: false })
/** Resize Table: the table's new range. */
export const openResizeTable = (range: string) => show({ kind: 'resize', range })

/** `A1:D10` as a dialog shows its range (`=$A$1:$D$10`), and back. */
const absolute = (range: string) => `=${range.replace(/([A-Z]+)(\d+)/g, '$$$1$$$2')}`
const plain = (text: string) => text.trim().replace(/^=/, '').replace(/\$/g, '')

/** The table parts New Table Style lists, in order. */
const PARTS = ['wholeTable', 'headerRow', 'totalRow', 'firstColumn', 'lastColumn', 'firstRowStripe', 'secondRowStripe', 'firstColumnStripe', 'secondColumnStripe']

/**
 * A thumbnail of a style from its parts, before it is saved (New Table Style's preview): each
 * cell's fill and text colour, the parts laid in the engine's order.
 */
function partsPreview(parts: Parts): Preview {
  const order = ['wholeTable', 'firstColumnStripe', 'secondColumnStripe', 'firstRowStripe', 'secondRowStripe', 'headerRow']
  return Array.from({ length: 5 }, (_, r) =>
    Array.from({ length: 5 }, (_, c) => {
      let fill: string | null = null
      let text: string | null = null
      let border: string | null = null
      for (const kind of order) {
        const part = parts[kind]
        if (!part) continue
        const applies =
          kind === 'wholeTable' ||
          (kind === 'headerRow' && r === 0) ||
          (r > 0 && kind === 'firstRowStripe' && (r - 1) % 2 === 0) ||
          (r > 0 && kind === 'secondRowStripe' && (r - 1) % 2 === 1)
        if (!applies) continue
        fill = shown(part.fill) ?? fill
        text = shown(part.color) ?? text
        border = shown(part.border) ?? border
      }
      return [fill, text, r === 0 ? border : null, r === 4 ? border : null, c === 0 ? border : null, c === 4 ? border : null] as PreviewCell
    }),
  )
}

/**
 * The gallery's dialogs: Format as Table (套用表格样式: where the data is, Only Format As
 * Table with its title rows, or Convert to a table with headers and filter buttons), New Table
 * Style (a name, each part's fill, text, bold, italic, border and inside lines, a preview, Set as
 * default) and Resize Table.
 */
export function TableStyleDialogs({ info }: { info: SheetInfo }) {
  const { run, query, t } = useKitEditor()
  const [dialog, setDialog] = useState<Dialog>(current)
  useEffect(() => {
    listeners.add(setDialog)
    return () => {
      listeners.delete(setDialog)
    }
  }, [])
  // Format as Table's choices.
  const [range, setRange] = useState('')
  const [mode, setMode] = useState<'format' | 'table'>('format')
  const [titleRows, setTitleRows] = useState(1)
  const [header, setHeader] = useState(true)
  const [filter, setFilter] = useState(true)
  // New Table Style's.
  const [name, setName] = useState('')
  const [parts, setParts] = useState<Parts>({})
  const [part, setPart] = useState('wholeTable')
  const [isDefault, setIsDefault] = useState(false)
  useEffect(() => {
    if (dialog?.kind === 'format' || dialog?.kind === 'resize') setRange(absolute(dialog.range))
    if (dialog?.kind === 'format') {
      setMode('format')
      setTitleRows(1)
      setHeader(true)
      setFilter(true)
    }
    if (dialog?.kind === 'new') {
      setName(dialog.name)
      setParts(dialog.parts)
      setPart('wholeTable')
      setIsDefault(dialog.isDefault)
    }
  }, [dialog])
  // Whether a picture sits in the first row of `range` (A1:D10; at most 256 columns looked at).
  const headerHasPictures = async (range: string) => {
    const match = /^(?:.*!)?([A-Z]+\d+)(?::([A-Z]+\d+))?$/.exec(range)
    if (!match) return false
    const start = cellParts(match[1])
    const end = cellParts(match[2] ?? match[1])
    for (let col = start.colIndex; col <= Math.min(end.colIndex, start.colIndex + 255); col += 1) {
      const cell = await query<{ picture?: unknown }>('cell.get', { cell: `${columnLetters(col)}${start.row}` })
      if (cell?.picture) return true
    }
    return false
  }
  if (!dialog) return null
  const close = () => {
    show(null)
    backToGrid()
  }
  const refocus = (event: Event) => event.preventDefault()

  if (dialog.kind === 'format') {
    const ok = async () => {
      const params =
        mode === 'format'
          ? { range: plain(range), style: dialog.style, mode, titleRows }
          : { range: plain(range), style: dialog.style, mode, header, filter, columnPrefix: t('tableColumnPrefix') }
      close()
      // A header row can't hold pictures: asked first, then they are cleared (the header is named 列1…).
      if (mode === 'table' && header && (await headerHasPictures(plain(range)))) {
        askConfirm({ title: t('tablePicturesTitle'), message: t('tablePicturesConfirm'), testId: 'sheet-table-pictures', onOk: () => void run('table.formatAs', { ...params, clearPictures: true }) })
        return
      }
      await run('table.formatAs', params)
    }
    return (
      <Modal open onOpenChange={(open) => (open ? undefined : close())}>
        <ModalContent size="sm" dismissible={false} aria-describedby={undefined} onCloseAutoFocus={refocus} data-testid="sheet-fat">
          <ModalHeader>
            <ModalTitle>{t('formatAsTableTitle')}</ModalTitle>
          </ModalHeader>
          <ModalBody>
            <div className="sheet-dialog-form">
              <label className="sheet-dialog-row">
                <span>{t('tableDataSource')}</span>
                <TextInput value={range} spellCheck={false} onChange={(event) => setRange(event.target.value)} data-testid="sheet-fat-range" />
              </label>
              <RadioGroup label={t('formatAsTableTitle')} value={mode} onChange={setMode} className="sheet-fat-modes">
                <Radio value="format" label={t('tableOnlyFormat')} testId="sheet-fat-format" />
                <label className="sheet-dialog-row sheet-dialog-indent">
                  <span>{t('tableTitleRows')}</span>
                  <TextInput
                    type="number"
                    min={0}
                    max={9}
                    width={74}
                    disabled={mode !== 'format'}
                    value={titleRows}
                    onChange={(event) => setTitleRows(Math.max(0, Math.min(9, Math.round(Number(event.target.value) || 0))))}
                    data-testid="sheet-fat-title-rows"
                  />
                </label>
                <Radio value="table" label={t('tableConvert')} testId="sheet-fat-table" />
                <div className="sheet-dialog-indent">
                  <Checkbox label={t('tableHasHeaders')} disabled={mode !== 'table'} checked={header} onChange={setHeader} testId="sheet-fat-header" />
                </div>
                <div className="sheet-dialog-indent">
                  <Checkbox label={t('tableFilterButtons')} disabled={mode !== 'table'} checked={filter} onChange={setFilter} testId="sheet-fat-filter" />
                </div>
              </RadioGroup>
            </div>
          </ModalBody>
          <ModalFooter className="sheet-dialog-actions">
            <Button variant="secondary" onClick={close} data-testid="sheet-fat-cancel">
              {t('cancel')}
            </Button>
            <Button variant="primary" onClick={() => void ok()} data-testid="sheet-fat-ok">
              {t('ok')}
            </Button>
          </ModalFooter>
        </ModalContent>
      </Modal>
    )
  }

  if (dialog.kind === 'resize') {
    const ok = async () => {
      if (info.tableInfo && plain(range) === plain(info.tableInfo.range)) return close()
      const done = await run('table.resize', { range: plain(range) })
      // A range the table can't take says why and leaves the table as it was.
      if (done != null) close()
      else if (info.tableInfo) setRange(absolute(info.tableInfo.range))
    }
    return (
      <Modal open onOpenChange={(open) => (open ? undefined : close())}>
        <ModalContent size="sm" dismissible={false} aria-describedby={undefined} onCloseAutoFocus={refocus} data-testid="sheet-resize">
          <ModalHeader>
            <ModalTitle>{t('resizeTableTitle')}</ModalTitle>
          </ModalHeader>
          <ModalBody>
            <label className="sheet-dialog-row">
              <span>{t('resizeTableRange')}</span>
              <TextInput
                value={range}
                autoFocus
                spellCheck={false}
                onChange={(event) => setRange(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === 'Enter') {
                    event.preventDefault()
                    void ok()
                  }
                }}
                data-testid="sheet-resize-range"
              />
            </label>
          </ModalBody>
          <ModalFooter className="sheet-dialog-actions">
            <Button variant="secondary" onClick={close} data-testid="sheet-resize-cancel">
              {t('cancel')}
            </Button>
            <Button variant="primary" onClick={() => void ok()} data-testid="sheet-resize-ok">
              {t('ok')}
            </Button>
          </ModalFooter>
        </ModalContent>
      </Modal>
    )
  }

  const value = parts[part] ?? {}
  const set = (change: Partial<Part>) =>
    setParts((was) => {
      const next: Part = { ...(was[part] ?? {}), ...change }
      for (const key of Object.keys(next) as Array<keyof Part>) if (next[key] === undefined || next[key] === false) delete next[key]
      const all = { ...was, [part]: next }
      if (!Object.keys(next).length) delete all[part]
      return all
    })
  const ok = async () => {
    if (!name.trim()) {
      toast('error', t('tableStyleNameEmpty'))
      return
    }
    const done = await run('table.newStyle', { name: name.trim(), elements: toObjects(parts), default: isDefault, ...(dialog.replace ? { replace: dialog.replace } : {}) })
    if (done != null) close()
  }
  return (
    <Modal open onOpenChange={(open) => (open ? undefined : close())}>
      <ModalContent size="lg" dismissible={false} aria-describedby={undefined} onCloseAutoFocus={refocus} data-testid="sheet-nts">
        <ModalHeader>
          <ModalTitle>{t(dialog.replace ? 'modifyTableStyleTitle' : 'newTableStyleTitle')}</ModalTitle>
        </ModalHeader>
        <ModalBody>
          <div className="sheet-dialog-form">
            <label className="sheet-dialog-row">
              <span>{t('tableStyleName')}</span>
              <TextInput value={name} autoFocus spellCheck={false} onChange={(event) => setName(event.target.value)} data-testid="sheet-nts-name" />
            </label>
            <div className="sheet-nts-body">
              <div>
                <div className="sheet-font-heading">{t('tableElement')}</div>
                {/* An element that has a format of its own shows in bold. */}
                <ListBox
                  className="sheet-function-list sheet-nts-parts"
                  label={t('tableElement')}
                  rows={PARTS.map((kind) => ({ key: kind, label: t(`tablePart:${kind}`), testId: `sheet-nts-el-${kind}`, data: { set: parts[kind] ? 'true' : undefined } }))}
                  selected={[part]}
                  onSelect={([kind]) => kind && setPart(kind)}
                />
              </div>
              <div className="sheet-nts-format">
                <div className="sheet-dialog-row">
                  <span>{t('tablePartFill')}</span>
                  <DialogColor value={shown(value.fill)} onChange={(fill) => set({ fill })} none={t('tableNoColor')} label={t('tablePartFill')} more testId="sheet-nts-fill" />
                </div>
                <div className="sheet-dialog-row">
                  <span>{t('tablePartText')}</span>
                  <DialogColor value={shown(value.color)} onChange={(color) => set({ color })} none={t('tableNoColor')} label={t('tablePartText')} more testId="sheet-nts-color" />
                </div>
                <div className="sheet-dialog-row">
                  <span>{t('tablePartBorder')}</span>
                  <DialogColor value={shown(value.border)} onChange={(border) => set({ border })} none={t('tableNoColor')} label={t('tablePartBorder')} more testId="sheet-nts-border" />
                </div>
                <div className="sheet-dialog-row">
                  <span>{t('tablePartLines')}</span>
                  <DialogColor value={shown(value.lines)} onChange={(lines) => set({ lines })} none={t('tableNoColor')} label={t('tablePartLines')} more testId="sheet-nts-lines" />
                </div>
                <Checkbox label={t('tablePartBold')} checked={value.bold === true} onChange={(bold) => set({ bold })} testId="sheet-nts-bold" />
                <Checkbox label={t('tablePartItalic')} checked={value.italic === true} onChange={(italic) => set({ italic })} testId="sheet-nts-italic" />
                {part.endsWith('Stripe') ? (
                  <label className="sheet-dialog-row">
                    <span>{t('tableStripeSize')}</span>
                    <TextInput type="number" min={1} max={9} width={74} value={value.size ?? 1} onChange={(event) => set({ size: Math.max(1, Math.min(9, Math.round(Number(event.target.value) || 1))) })} data-testid="sheet-nts-size" />
                  </label>
                ) : null}
                <Button variant="ghost" className="sheet-nts-clear" onClick={() => setParts((was) => Object.fromEntries(Object.entries(was).filter(([kind]) => kind !== part)))} data-testid="sheet-nts-clear-part">
                  {t('tableClearPart')}
                </Button>
              </div>
              <div>
                <div className="sheet-font-heading">{t('tablePreview')}</div>
                <span data-testid="sheet-nts-preview">
                  <Thumbnail preview={partsPreview(parts)} />
                </span>
              </div>
            </div>
            <Checkbox label={t('tableSetDefault')} checked={isDefault} onChange={setIsDefault} testId="sheet-nts-default" />
          </div>
        </ModalBody>
        <ModalFooter className="sheet-dialog-actions">
          <Button variant="secondary" onClick={close} data-testid="sheet-nts-cancel">
            {t('cancel')}
          </Button>
          <Button variant="primary" onClick={() => void ok()} data-testid="sheet-nts-ok">
            {t('ok')}
          </Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  )
}

/**
 * The table style gallery (开始 › 套用表格样式): Preset Styles, the theme
 * colour row (Text 1 and six accents; the styles below follow the colour chosen), the light,
 * medium and dark styles, the workbook's own styles (a press on the corner's × deletes one), and
 * New Table Style. A style chosen outside a table opens Format as Table's dialog; inside one it
 * restyles that table, and Convert to Range and Clear Table Style join the list. A right-click on a
 * style offers Set As Default (and Modify and Delete for the workbook's own).
 */
export function TableStyleGallery({ info, testId = 'sheet-table' }: { info: SheetInfo; testId?: string }) {
  const { run, t } = useKitEditor()
  const [slot, setSlot] = useState<number | null>(null)
  const [menu, setMenu] = useState<{ name: string; custom: boolean; at: ContextMenuPoint } | null>(null)
  const gallery = useEngineQuery<Gallery>('table.styles', slot == null ? {} : { slot }, info.tableInfo?.style ?? null)
  if (!gallery) return <div className="sheet-table-gallery" data-testid={`${testId}-gallery`} />
  const inTable = gallery.table != null
  const choose = (name: string) => {
    setMenu(null)
    if (inTable) void run('table.style', { style: name }).finally(backToGrid)
    else openFormatAsTable(name, gallery.range ?? info.selection)
  }
  // A right-click (or the Context Menu key) on a style: its menu at the pointer, or under the
  // style; the grid's own menu does not open too.
  const right = (event: ReactMouseEvent | ReactKeyboardEvent, name: string, custom: boolean) => {
    event.stopPropagation()
    const box = (event.target as HTMLElement).getBoundingClientRect()
    const at = 'clientX' in event && (event.clientX || event.clientY) ? { x: event.clientX, y: event.clientY } : { x: box.left, y: box.bottom }
    setMenu({ name, custom, at })
  }
  // A built-in style by its name in the editor's language; the workbook's own by theirs.
  const styleName = (name: string) => {
    const builtIn = /^TableStyle(Light|Medium|Dark)(\d+)$/.exec(name)
    return builtIn ? t(`tableStyleName:${builtIn[1].toLowerCase()}`, { n: builtIn[2] }) : name
  }
  const styles = (label: string, list: Array<{ name: string; preview: Preview }>, custom: boolean) => (
    <StyleGrid
      label={label}
      cellRole="button"
      columns={4}
      cellSize={STYLE_CELL}
      gap={6}
      selected={gallery.current}
      items={list.map((style) => ({
        key: style.name,
        label: styleName(style.name),
        preview: <Thumbnail preview={style.preview} />,
        removable: custom,
        mark:
          gallery.default === style.name ? (
            <span title={t('tableIsDefault')} data-testid={`${testId}-default-mark`}>
              <Star size={10} fill="currentColor" aria-hidden="true" />
            </span>
          ) : undefined,
        testId: `${testId}-${style.name}`,
        removeTestId: `${testId}-delete-${style.name}`,
        data: { default: gallery.default === style.name ? 'true' : undefined },
      }))}
      onPick={choose}
      onContextMenu={(name, event) => right(event, name, custom)}
      onRemove={custom ? (name) => void run('table.deleteStyle', { name }) : undefined}
      removeLabel={() => t('tableDeleteStyle')}
      className="sheet-table-grid"
    />
  )
  const own = gallery.custom.find((style) => style.name === menu?.name)
  return (
    <div className="sheet-table-gallery" data-testid={`${testId}-gallery`}>
      <div className="sheet-table-scroll">
        <div className="sheet-table-title">{t('tablePresetStyles')}</div>
        <div className="sheet-table-colors">
          <span>{t('tableThemeColor')}</span>
          {/* A colour only changes the styles shown: the panel stays open. */}
          <div className="sheet-table-swatches" data-keep-open="">
            <StyleGrid
              label={t('tableThemeColor')}
              cellRole="menuitem"
              columns={gallery.colors.length}
              cellSize={18}
              gap={6}
              selected={String(gallery.slot)}
              items={gallery.colors.map((color, index) => ({
                key: String(index),
                label: color,
                preview: gallery.slot === index ? <Check size={11} aria-hidden="true" /> : null,
                style: { background: color },
                testId: `${testId}-color-${index}`,
              }))}
              onPick={(index) => setSlot(Number(index))}
            />
          </div>
        </div>
        {gallery.groups.map((group) => (
          <div key={group.id} className="sheet-table-group" data-testid={`${testId}-group-${group.id}`}>
            <div className="sheet-font-heading">{t(`tableGroup:${group.id}`)}</div>
            {styles(t(`tableGroup:${group.id}`), group.styles, false)}
          </div>
        ))}
        {gallery.custom.length ? (
          <div className="sheet-table-group" data-testid={`${testId}-group-custom`}>
            <div className="sheet-font-heading">{t('tableGroup:custom')}</div>
            {styles(t('tableGroup:custom'), gallery.custom, true)}
          </div>
        ) : null}
      </div>
      {/* A style's right-click menu, at the pointer. */}
      <ContextMenu at={menu?.at ?? null} onClose={() => setMenu(null)} testId={`${testId}-menu`}>
        {menu ? (
          <>
            <MenuItem label={t('tableSetAsDefault')} onSelect={() => void run('table.setDefaultStyle', { name: menu.name })} testId={`${testId}-menu-default`} />
            {menu.custom && own ? (
              <>
                <MenuItem label={t('tableModifyStyle')} onSelect={() => openNewTableStyle({ name: own.name, parts: own.elements, isDefault: gallery.default === own.name })} testId={`${testId}-menu-modify`} />
                <MenuItem label={t('tableDeleteStyle')} onSelect={() => void run('table.deleteStyle', { name: menu.name })} testId={`${testId}-menu-delete`} />
              </>
            ) : null}
          </>
        ) : null}
      </ContextMenu>
      <div className="sheet-table-actions">
        {inTable ? (
          <>
            <MenuItem label={t('tableConvertToRange')} onSelect={() => void run('table.convertToRange', {}).finally(backToGrid)} testId={`${testId}-convert`} />
            <MenuItem label={t('tableClearStyle')} tone="danger-hover" onSelect={() => void run('table.style', { style: 'None' }).finally(backToGrid)} testId={`${testId}-clear`} />
          </>
        ) : null}
        <MenuItem label={t('tableNewStyle')} onSelect={() => openNewTableStyle()} testId={`${testId}-new`} />
      </div>
    </div>
  )
}

/** Home › 套用表格样式: the gallery under its button (greyed for several areas or a protected sheet). */
export function FormatAsTableMenu({ info }: { info: SheetInfo }) {
  const { enabled, phrase: p } = useKitEditor()
  return (
    <RibbonMenu icon={Table2} label={p('Format as Table')} size="large" testId="sheet-format-table" disabled={!enabled('table.formatAs')}>
      <TableStyleGallery info={info} />
    </RibbonMenu>
  )
}

/**
 * The Table Design tab (表格工具): the table's name and Resize Table, Remove Duplicates and
 * Convert to Range, the style options (each takes effect at once), and the style gallery.
 */
export function TableDesignTab({ info }: { info: SheetInfo }) {
  const { run, t, phrase: p } = useKitEditor()
  const [totalAttempt, setTotalAttempt] = useState(0)
  const table = info.tableInfo
  if (!table) return null
  const option = (key: keyof typeof table, command: string, label: string, testId: string) => (
    <Checkbox
      key={`${String(key)}-${String(table[key])}-${key === 'totals' ? totalAttempt : 0}`}
      label={label}
      className="sheet-table-option"
      defaultChecked={table[key] === true}
      onChange={(on) => void run(command, { [command.slice('table.'.length)]: on }).finally(() => {
        // A refused Total Row leaves the table unchanged. Restore the checkbox then too.
        if (key === 'totals') setTotalAttempt((n) => n + 1)
        backToGrid()
      })}
      testId={testId}
    />
  )
  // A refused name goes back to the table's own (the field shows the engine's name again).
  const rename = (typed: string) => {
    const name = typed.trim()
    if (name && name !== table.name) void run('table.rename', { name })
  }
  return (
    <>
      <RibbonGroup label={p('Properties')} icon={TableProperties}>
        <RibbonStack>
          <label className="sheet-dialog-row">
            <span>{t('tableName')}</span>
            <TextInput size="2xs" width={110} value={table.name} onCommit={rename} onDone={backToGrid} data-testid="sheet-table-name" />
          </label>
          <RibbonButton label={p('Resize Table')} onClick={() => openResizeTable(table.range)} data-testid="sheet-table-resize" />
        </RibbonStack>
        <RibbonStack>
          <RibbonButton label={p('Remove Duplicates')} onClick={() => void run('table.removeDuplicates')} data-testid="sheet-table-dedupe" />
          <RibbonButton label={p('Convert to Range')} onClick={() => void run('table.convertToRange', {}).finally(backToGrid)} data-testid="sheet-table-to-range" />
        </RibbonStack>
      </RibbonGroup>
      <RibbonGroup label={p('Table Style Options')} icon={Table2}>
        <div className="sheet-table-options">
          {option('header', 'table.headerRow', p('Header Row'), 'sheet-table-opt-header')}
          {option('totals', 'table.totalRow', p('Total Row'), 'sheet-table-opt-totals')}
          {option('bandedRows', 'table.bandedRows', p('Banded Rows'), 'sheet-table-opt-banded-rows')}
          {option('firstCol', 'table.firstColumn', p('First Column'), 'sheet-table-opt-first-col')}
          {option('lastCol', 'table.lastColumn', p('Last Column'), 'sheet-table-opt-last-col')}
          {option('bandedCols', 'table.bandedColumns', p('Banded Columns'), 'sheet-table-opt-banded-cols')}
          {option('filter', 'table.filterButton', p('Filter Button'), 'sheet-table-opt-filter')}
        </div>
      </RibbonGroup>
      <RibbonGroup label={p('Table Styles')} icon={Table2}>
        <RibbonMenu icon={Table2} label={p('Table Styles')} size="large" testId="sheet-table-design-styles">
          <TableStyleGallery info={info} testId="sheet-table-design" />
        </RibbonMenu>
      </RibbonGroup>
    </>
  )
}
