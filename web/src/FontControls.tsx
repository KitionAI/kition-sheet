import { useContext, useEffect, useRef, useState } from 'react'
import { PaintbrushIcon as Paintbrush } from '@kition/tessera/icons/react'
import { MenuButton, RibbonButton, RibbonPresentationContext, isMac, pageFonts, readKitStore, toast, useKitEditor, useReadOnly, writeKitStore, type IconComponent, type PageFont } from '@kition/base/editor'
import { ColorMenu, ComboInput, MenuButton as AnchoredMenuButton, RibbonSplit, RibbonSplitArrow, SwatchButton, useDropPanelClose, type ColorMenuPart, type ComboInputOption } from '@kition/tessera/ui'
import { engineManifest } from './engine'
import { FONTS, SIZES, backToGrid, fontMatches, type FontChoice, type SheetInfo } from './sheet'

/** How long a second click may follow the first to make a double-click (the format painter's). */
const DOUBLE_CLICK_MS = 400

/** How many fonts the Font list keeps under Recently Used. */
const RECENT_FONTS = 6
/** How many colours a colour menu keeps under Recent Colors. */
const RECENT_COLORS = 10

const storedList = (key: string) => readKitStore<string[]>('sheet', key, (raw) => (Array.isArray(raw) && raw.every((item) => typeof item === 'string') ? (raw as string[]) : undefined)) ?? []
const remember = (key: string, value: string, most: number) => {
  const list = [value, ...storedList(key).filter((item) => item !== value)].slice(0, most)
  writeKitStore('sheet', key, list)
  return list
}

/** The open stand-ins the engine draws the common Windows fonts in, so the Font list can show them too. */
const STAND_INS: PageFont[] = [
  { path: 'fonts/carlito/Carlito-Regular.ttf', fontFamily: 'Carlito' },
  { path: 'fonts/caladea/Caladea-Regular.ttf', fontFamily: 'Caladea' },
  { path: 'fonts/arimo/Arimo-Variable.ttf', fontFamily: 'Arimo' },
  { path: 'fonts/tinos/Tinos-Regular.ttf', fontFamily: 'Tinos' },
  { path: 'fonts/cousine/Cousine-Regular.ttf', fontFamily: 'Cousine' },
  { path: 'fonts/ma-shan-zheng/MaShanZheng-Regular.ttf', fontFamily: 'Ma Shan Zheng' },
]
let standInsAdded = false
/**
 * Adds the stand-ins to the page's fonts once; each is read the first time text is drawn in it (the
 * Font list's rows).
 */
function registerStandIns() {
  if (standInsAdded || typeof FontFace === 'undefined') return
  standInsAdded = true
  pageFonts(engineManifest(), STAND_INS)
}

/**
 * Home › Clipboard › Format Painter: a click picks up the selection's formats for
 * one paint, a double-click keeps the painter up until it is clicked again or Esc is pressed. It
 * shows pressed while the painter is up, and is unavailable while a cell is typed.
 */
export function FormatPainterButton({ info }: { info: SheetInfo; primary?: boolean }) {
  const { run, enabled, t } = useKitEditor()
  const readOnly = useReadOnly()
  const disabled = readOnly || info.editing || !enabled('edit.formatPainter')
  const closing = useRef(0)
  // The Single line panel it sits in (Home › Clipboard's More panel), closed by a choice.
  const closePanel = useDropPanelClose()
  return (
    <RibbonButton
      icon={Paintbrush}
      label={t('formatPainter')}
      title={t('formatPainterTip')}
      size="large"
      pressed={info.formatPainter != null}
      disabled={disabled}
      onClick={(event) => {
        // The second click of a double-click is the double-click's.
        if (event.detail > 1) return
        void run('edit.formatPainter', {}).finally(backToGrid)
        // Single line's panel closes once no double-click follows.
        window.clearTimeout(closing.current)
        closing.current = window.setTimeout(() => closePanel?.(), DOUBLE_CLICK_MS)
      }}
      onDoubleClick={() => {
        window.clearTimeout(closing.current)
        closePanel?.()
        void run('edit.formatPainter', { sticky: true }).finally(backToGrid)
      }}
      data-testid="sheet-format-painter"
      data-sticky={info.formatPainter === 'sticky' || undefined}
    />
  )
}

/** A font's row in the Font list (under `group`, or a search result): shown in its own face. */
function fontRow(font: FontChoice, testId: string, group?: string): ComboInputOption {
  // A Chinese name tells its English one on hover.
  const title = font.also[0] && /[^\x00-\x7f]/.test(font.name) ? `${font.name} (${font.also[0]})` : undefined
  return { value: font.name, label: title ? <span title={title}>{font.name}</span> : font.name, group, style: { fontFamily: font.css }, testId: `${testId}-${font.name}` }
}

/**
 * Home › Font › Font: a box showing the active cell's font (the selected characters' while a cell
 * is typed; empty when they differ) that takes a typed name, and a list of fonts, each shown in its
 * own face: a search field (a name, its initials or its pinyin), Recently Used (latest first), and
 * All Fonts; the cell's font is checked.
 */
export function FontNamePicker({ info }: { info: SheetInfo }) {
  const { run, enabled, t } = useKitEditor()
  const readOnly = useReadOnly()
  const current = info.style.font?.fontFamily ?? ''
  // Narrower in Single line's row, so Home fits there.
  const inline = useContext(RibbonPresentationContext) === 'primary'
  const disabled = readOnly || !enabled('format.fontName')
  const [recent, setRecent] = useState(() => storedList('recentFonts'))
  useEffect(registerStandIns, [])
  const apply = (name: string) => {
    const clean = name.trim()
    if (!clean) return
    const known = FONTS.find((font) => [font.name, ...font.also].some((other) => other.toLowerCase() === clean.toLowerCase()))
    const chosen = known?.name ?? clean
    setRecent(remember('recentFonts', chosen, RECENT_FONTS))
    void run('format.fontName', { fontFamily: chosen }).finally(backToGrid)
  }
  const recentRows = recent.map((name) => fontRow(FONTS.find((font) => font.name === name) ?? { name, also: [], css: `"${name}"` }, 'sheet-font-recent', t('fontRecent')))
  return (
    <ComboInput
      value={current}
      options={[...recentRows, ...FONTS.map((font) => fontRow(font, 'sheet-font-item', t('fontAll')))]}
      groupTestIds={{ [t('fontRecent')]: 'sheet-font-recent', [t('fontAll')]: 'sheet-font-all' }}
      search={{
        placeholder: t('fontSearch'),
        results: (query) => FONTS.filter((font) => fontMatches(font, query)).map((font) => fontRow(font, 'sheet-font-result')),
        heading: (count) => t('fontResults', { count }),
      }}
      emptyText={t('fontNoResults')}
      label={t('fontBox')}
      placeholder={t('fontBox')}
      arrowLabel={t('fontMore')}
      width={inline ? 90 : 132}
      primary
      disabled={disabled}
      className="sheet-font-combo"
      onCommit={apply}
      onDone={backToGrid}
      testId="sheet-font"
    />
  )
}

/**
 * Home › Font › Font Size: a box showing the active cell's size that takes a typed size (1–409
 * points; anything else is refused with a message and the box goes back), and the list of
 * sizes, the cell's checked. The arrow and the list leave the keyboard with the grid.
 */
export function FontSizePicker({ info }: { info: SheetInfo }) {
  const { run, enabled, t } = useKitEditor()
  const readOnly = useReadOnly()
  const size = info.style.font?.fontSize ?? 11
  const inline = useContext(RibbonPresentationContext) === 'primary'
  const disabled = readOnly || !enabled('format.fontSize')
  const apply = (value: string) => {
    const number = Number(value.trim())
    if (!value.trim() || !Number.isFinite(number) || number < 1 || number > 409) {
      toast('error', t('fontSizeRange'))
      return
    }
    void run('format.fontSize', { fontSize: number }).finally(backToGrid)
  }
  return (
    <ComboInput
      value={String(size)}
      options={SIZES.map((value) => ({ value: String(value), testId: `sheet-size-item-${value}` }))}
      label={t('fontSizeBox')}
      arrowLabel={t('fontSizeList')}
      width={inline ? 52 : 64}
      keepFocus
      primary
      disabled={disabled}
      onCommit={apply}
      onDone={backToGrid}
      testId="sheet-size"
    />
  )
}

/** The shortcut key's name in tooltips: ⌘ on a Mac, Ctrl+ elsewhere. */
export const shortcutKey = () => (isMac() ? '⌘' : 'Ctrl+')

/** The test ids of a colour menu's parts, the kit's own (`${testId}-colors`, `-hex-ok`, ...). */
export const colorMenuIds = (testId: string): Partial<Record<ColorMenuPart, string>> => ({
  none: `${testId}-none`,
  colors: `${testId}-colors`,
  recent: `${testId}-recent`,
  hex: `${testId}-hex`,
  'hex-apply': `${testId}-hex-ok`,
  picker: `${testId}-picker`,
})

/** No swatch is marked as chosen: the menus pick a colour to apply. */
export const noSwatchMarked = () => false

/**
 * A colour split button (Font Color, Fill Color): the button applies the colour
 * last chosen (shown under its icon, remembered for the next time), the arrow opens the colours —
 * Automatic (or No Fill), the palette, Recent Colors, and More Colors (the system's colour well,
 * or `#RGB` / `#RRGGBB` typed).
 */
export function ColorSplit({ command, noneLabel, icon, label, store, initial, testId }: { primary?: boolean; command: string; noneLabel: string; icon: IconComponent; label: string; store: string; initial: string; testId: string }) {
  const { run, enabled, t } = useKitEditor()
  const readOnly = useReadOnly()
  const [color, setColor] = useState(() => readKitStore<string>('sheet', store, (raw) => (typeof raw === 'string' && /^#[0-9A-F]{6}$/i.test(raw) ? raw : undefined)) ?? initial)
  const [recent, setRecent] = useState(() => storedList(`${store}Recent`))
  const disabled = readOnly || !enabled(command)
  const apply = (value: string) => {
    void run(command, { color: { rgb: value } }).finally(backToGrid)
  }
  const choose = (value: string) => {
    const upper = value.toUpperCase()
    setColor(upper)
    writeKitStore('sheet', store, upper)
    setRecent(remember(`${store}Recent`, upper, RECENT_COLORS))
    apply(upper)
  }
  return (
    <RibbonSplit size="icon" primary>
      <RibbonButton icon={icon} label={label} size="icon" swatch={color} primary disabled={disabled} onClick={() => apply(color)} data-testid={`${testId}-apply`} data-color={color} />
      <MenuButton trigger={({ toggle, open }) => <RibbonSplitArrow label={`${label} — ${t('colorMenu')}`} open={open} primary disabled={disabled} onClick={toggle} data-testid={testId} />}>
        <ColorMenu
          value={color}
          selected={noSwatchMarked}
          oneGrid
          more="native"
          recent={recent}
          none={{ label: noneLabel, onPick: () => void run(command, { color: { auto: true } }).finally(backToGrid) }}
          labels={{ recent: t('colorRecent'), more: t('colorMore'), hex: t('colorHex'), apply: t('colorApply') }}
          onBadHex={() => toast('error', t('colorBad'))}
          onPick={choose}
          testIds={colorMenuIds(testId)}
        />
      </MenuButton>
    </RibbonSplit>
  )
}

/**
 * A colour in a dialog (Format Cells, New Table Style): a swatch showing the colour's hex that
 * opens its colours, as the ribbon's do: No Color (or Automatic) on top, the palette, More Colors
 * where `more` (the system's colour well), and `#RGB` / `#RRGGBB` typed with Apply. Escape or a
 * press outside closes only the menu, and the keyboard goes back to the swatch.
 */
export function DialogColor({ value, onChange, none, label, more = false, testId }: { value: string | undefined; onChange: (color: string | undefined) => void; none: string; label?: string; more?: boolean; testId: string }) {
  const { t } = useKitEditor()
  const [open, setOpen] = useState(false)
  return (
    <AnchoredMenuButton
      open={open}
      onOpenChange={setOpen}
      label={label ?? none}
      menuTestId={`${testId}-panel`}
      // Inside the dialog, not at the end of the page: the dialog keeps the keyboard in it (the
      // grid's text input takes it back after any press outside the dialog).
      portal={false}
      trigger={({ open: shown, toggle }) => (
        <SwatchButton color={value ?? null} label={value ?? none} size="sm" className="sheet-color-value" aria-label={label} aria-expanded={shown} onClick={toggle} data-testid={testId} data-color={value ?? ''} />
      )}
    >
      <ColorMenu
        value={value}
        selected={noSwatchMarked}
        oneGrid
        more={more ? 'native' : false}
        none={{
          label: none,
          onPick: () => {
            onChange(undefined)
            setOpen(false)
          },
        }}
        labels={more ? { more: t('colorMore'), hex: t('colorHex'), apply: t('colorApply') } : { hex: t('colorHex'), apply: t('colorApply') }}
        onBadHex={() => toast('error', t('colorBad'))}
        onPick={(color) => {
          onChange(color.toUpperCase())
          setOpen(false)
        }}
        testIds={colorMenuIds(testId)}
      />
    </AnchoredMenuButton>
  )
}
