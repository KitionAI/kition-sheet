import { useEffect, useId, useMemo, useState } from 'react'
import { Button, Checkbox, ColorGrid, Modal, ModalBody, ModalContent, ModalFooter, ModalHeader, ModalTitle, Select, TextInput, useKitEditor } from '@kition/base/editor'
import { ListBox, Tabs, tabIdOf } from '@kition/tessera/ui'
import { FONTS, SIZES, backToGrid, type SheetInfo } from './sheet'
import { DialogColor } from './FontControls'

type Color = { rgb?: string; theme?: string; mods?: unknown[]; auto?: boolean } | null | undefined
type Line = { style?: string; color?: Color }
/** The active cell's whole format, as `cell.get` answers it. */
type Full = {
  font?: { fontFamily?: string; fontSize?: number; bold?: boolean; italic?: boolean; underline?: string; strikethrough?: 'none' | 'single'; color?: Color; baseline?: number }
  fill?: { none?: boolean; color?: Color; pattern?: { preset?: string; fg?: Color; bg?: Color } }
  borders?: Record<string, Line>
  align?: { horizontal?: string; vertical?: string; wrap?: boolean; shrink?: boolean; indentLevel?: number; rotation?: number; textDirection?: string }
  numberFormat?: string
  protection?: { locked?: boolean; hidden?: boolean }
}

/** A cell's raised or lowered text as the shared `baseline` ratio, and back. */
const BASELINE: Record<string, number> = { baseline: 0, superscript: 0.3, subscript: -0.25 }
const vertOf = (ratio: number | undefined) => (ratio === undefined || ratio === 0 ? 'baseline' : ratio > 0 ? 'superscript' : 'subscript')

let opened = 0
const listeners = new Set<(count: number) => void>()
/** Opens Format Cells (Cmd/Ctrl+1, Home › Format › Format Cells…, the cell menu, a command's request). */
export const openFormatCells = () => {
  opened += 1
  for (const listener of listeners) listener(opened)
}

const hexOf = (color: Color) => color?.rgb?.toUpperCase()
/** The orientation the dialog shows: degrees counterclockwise, as a person types them; `align.rotation` is clockwise. */
const shownRotation = (align: Full['align']) => (align?.textDirection === 'stacked' ? 0 : 0 - (align?.rotation ?? 0))

const TABS = ['number', 'alignment', 'font', 'border', 'fill', 'protection'] as const
type Tab = (typeof TABS)[number]

/** Number's categories, in their order, and the format each makes. */
const CATEGORIES = ['general', 'number', 'currency', 'accounting', 'date', 'time', 'percent', 'fraction', 'scientific', 'text', 'custom'] as const
type Category = (typeof CATEGORIES)[number]
const DATES = ['yyyy/m/d', 'yyyy"年"m"月"d"日"', 'yyyy"年"m"月"', 'm"月"d"日"', 'yyyy-mm-dd', 'm/d/yy', 'd-mmm-yy', 'aaaa']
const TIMES = ['h:mm:ss', 'h:mm', 'h"时"mm"分"ss"秒"', 'h:mm AM/PM', 'yyyy/m/d h:mm']
const FRACTIONS = ['# ?/?', '# ??/??', '# ?/2', '# ?/4', '# ?/10']
const CUSTOM = ['General', '0', '0.00', '#,##0', '#,##0.00', '0%', '0.00%', '0.00E+00', '@', 'yyyy/m/d', 'h:mm:ss', '[Red]-0.00']
const SYMBOLS = ['¥', '$', '€', '£', '']

/** Which category a format code belongs to (Custom when none makes it). */
function categoryOf(code: string): Category {
  if (!code || code === 'General') return 'general'
  if (code === '@') return 'text'
  if (code.startsWith('_(')) return 'accounting'
  if (/E\+/.test(code)) return 'scientific'
  if (code.includes('%')) return 'percent'
  if (FRACTIONS.includes(code)) return 'fraction'
  if (DATES.includes(code)) return 'date'
  if (TIMES.includes(code)) return 'time'
  if (/^"?[¥$€£]"?#,##0/.test(code)) return 'currency'
  if (/^(#,##)?0(\.0+)?(;\[Red\]-(#,##)?0(\.0+)?)?$/.test(code)) return 'number'
  return 'custom'
}
const decimalsOf = (code: string) => /\.(0+)/.exec(code)?.[1].length ?? 0
const zeros = (n: number) => (n > 0 ? `.${'0'.repeat(n)}` : '')

// The engine's words (`cell.get`, `format.set`); their labels are the strings `fcH:General`, ….
const H_ALIGN = ['general', 'left', 'center', 'right', 'fill', 'justify', 'centerAcross', 'distributed']
const V_ALIGN = ['top', 'center', 'bottom', 'justify', 'distributed']
const UNDERLINES = ['none', 'single', 'double', 'singleAccounting', 'doubleAccounting']
/** The label key of an engine word: `centerAcross` is `CenterAcross`. */
const labelOf = (word: string) => word.charAt(0).toUpperCase() + word.slice(1)
const LINES = ['thin', 'medium', 'thick', 'dashed', 'dotted', 'double', 'hair']
const EDGES = ['top', 'bottom', 'left', 'right', 'insideHorizontal', 'insideVertical', 'diagonalDown', 'diagonalUp'] as const
type Edge = (typeof EDGES)[number]

/**
 * Format Cells, the 单元格格式 dialog: Number (a category, its decimal places, thousands
 * separator, currency symbol or format list, and a sample of the active cell), Alignment
 * (horizontal, vertical, indent, rotation, wrap, shrink, merge), Font (font, style, size,
 * underline, colour, strikethrough, superscript, subscript, preview), Border (none, outline,
 * inside, each edge, line style and colour), Fill (no colour, the palette, More Colors) and
 * Protection (locked, hidden). OK sets what changed, in one undo step.
 */
export function FormatCellsDialog({ info }: { info: SheetInfo }) {
  const { run, query, t } = useKitEditor()
  const [count, setCount] = useState(opened)
  const [shown, setShown] = useState(false)
  const [tab, setTab] = useState<Tab>('number')
  const [start, setStart] = useState<Full>({})
  // Number.
  const [category, setCategory] = useState<Category>('general')
  const [decimals, setDecimals] = useState(2)
  const [thousands, setThousands] = useState(false)
  const [redNegative, setRedNegative] = useState(false)
  const [symbol, setSymbol] = useState('¥')
  const [listed, setListed] = useState('')
  const [custom, setCustom] = useState('General')
  const [sample, setSample] = useState('')
  // Alignment.
  const [h, setH] = useState('general')
  const [v, setV] = useState('bottom')
  const [indent, setIndent] = useState(0)
  const [rotation, setRotation] = useState(0)
  const [wrap, setWrap] = useState(false)
  const [shrink, setShrink] = useState(false)
  const [merge, setMerge] = useState(false)
  // Font.
  const [font, setFont] = useState('')
  const [bold, setBold] = useState(false)
  const [italic, setItalic] = useState(false)
  const [size, setSize] = useState(11)
  const [underline, setUnderline] = useState('none')
  const [fontColor, setFontColor] = useState<string | undefined>()
  const [strike, setStrike] = useState(false)
  const [vert, setVert] = useState('baseline')
  // Border.
  const [line, setLine] = useState('thin')
  const [lineColor, setLineColor] = useState('#000000')
  const [edges, setEdges] = useState<Array<{ preset: string; style: string; color: string }>>([])
  const [drawn, setDrawn] = useState<Partial<Record<Edge, boolean>>>({})
  // Fill.
  const [fill, setFill] = useState<string | null | undefined>(undefined)
  // Protection.
  const [locked, setLocked] = useState(true)
  const [hidden, setHidden] = useState(false)
  const pages = useId()

  useEffect(() => {
    listeners.add(setCount)
    return () => {
      listeners.delete(setCount)
    }
  }, [])
  // Each opening reads the active cell's format afresh.
  useEffect(() => {
    if (count === 0) return
    setShown(true)
    setTab('number')
    void query<{ style?: Full }>('cell.get', { cell: info.active }).then((cell) => {
      const st = cell?.style ?? {}
      setStart(st)
      const code = st.numberFormat ?? 'General'
      const cat = categoryOf(code)
      setCategory(cat)
      setDecimals(cat === 'general' ? 2 : decimalsOf(code))
      setThousands(code.includes('#,##0'))
      setRedNegative(code.includes('[Red]'))
      // The cell's own currency symbol (a $ cell once showed ¥ and OK changed it).
      if (cat === 'currency' || cat === 'accounting') setSymbol(SYMBOLS.find((sign) => sign && code.includes(sign)) ?? '')
      setListed(code)
      setCustom(code)
      setH(st.align?.horizontal ?? 'general')
      setV(st.align?.vertical ?? 'bottom')
      setIndent(st.align?.indentLevel ?? 0)
      setRotation(shownRotation(st.align))
      setWrap(st.align?.wrap === true)
      setShrink(st.align?.shrink === true)
      setMerge(false)
      setFont(st.font?.fontFamily ?? '')
      setBold(st.font?.bold === true)
      setItalic(st.font?.italic === true)
      setSize(st.font?.fontSize ?? 11)
      setUnderline(st.font?.underline ?? 'none')
      setFontColor(hexOf(st.font?.color))
      setStrike(st.font?.strikethrough === 'single')
      setVert(vertOf(st.font?.baseline))
      setEdges([])
      setDrawn(Object.fromEntries(EDGES.map((edge) => [edge, false])))
      setFill(undefined)
      setLocked(st.protection?.locked !== false)
      setHidden(st.protection?.hidden === true)
    })
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per opening
  }, [count])

  const code = useMemo(() => {
    const sep = thousands ? '#,##0' : '0'
    switch (category) {
      case 'general':
        return 'General'
      case 'number':
        return redNegative ? `${sep}${zeros(decimals)};[Red]-${sep}${zeros(decimals)}` : `${sep}${zeros(decimals)}`
      case 'currency':
        return `${symbol ? `"${symbol}"` : ''}#,##0${zeros(decimals)}`
      case 'accounting':
        return `_(${symbol ? `"${symbol}"` : ''}* #,##0${zeros(decimals)}_);_(${symbol ? `"${symbol}"` : ''}* (#,##0${zeros(decimals)});_(${symbol ? `"${symbol}"` : ''}* "-"??_);_(@_)`
      case 'percent':
        return `0${zeros(decimals)}%`
      case 'scientific':
        return `0${zeros(decimals)}E+00`
      case 'text':
        return '@'
      case 'date':
        return DATES.includes(listed) ? listed : DATES[0]
      case 'time':
        return TIMES.includes(listed) ? listed : TIMES[0]
      case 'fraction':
        return FRACTIONS.includes(listed) ? listed : FRACTIONS[0]
      default:
        return custom.trim() || 'General'
    }
  }, [category, custom, decimals, listed, redNegative, symbol, thousands])
  // The active cell's value as the format shows it.
  useEffect(() => {
    if (!shown) return
    const quoted = code.replace(/"/g, '""')
    void query<unknown>('formula.evaluate', { formula: `=TEXT(${info.active},"${quoted}")` }).then((value) => setSample(value == null ? '' : String(value)))
  }, [code, info.active, query, shown])

  if (!shown) return null
  const close = () => {
    setShown(false)
    backToGrid()
  }
  const ok = async () => {
    const style: Record<string, unknown> = {}
    if (code !== (start.numberFormat ?? 'General')) style.numberFormat = code
    const align: Record<string, unknown> = {}
    if (h !== (start.align?.horizontal ?? 'general')) align.horizontal = h
    if (v !== (start.align?.vertical ?? 'bottom')) align.vertical = v
    if (indent !== (start.align?.indentLevel ?? 0)) align.indentLevel = indent
    if (rotation !== shownRotation(start.align)) align.rotation = 0 - Math.max(-90, Math.min(90, rotation))
    if (wrap !== (start.align?.wrap === true)) align.wrap = wrap
    if (shrink !== (start.align?.shrink === true)) align.shrink = shrink
    if (Object.keys(align).length) style.align = align
    const f: Record<string, unknown> = {}
    if (font && font !== start.font?.fontFamily) f.fontFamily = font
    if (bold !== (start.font?.bold === true)) f.bold = bold
    if (italic !== (start.font?.italic === true)) f.italic = italic
    if (size !== (start.font?.fontSize ?? 11)) f.fontSize = size
    if (underline !== (start.font?.underline ?? 'none')) f.underline = underline
    if (fontColor !== hexOf(start.font?.color)) f.color = fontColor ? { rgb: fontColor } : { auto: true }
    if (strike !== (start.font?.strikethrough === 'single')) f.strikethrough = strike ? 'single' : 'none'
    if (vert !== vertOf(start.font?.baseline)) f.baseline = BASELINE[vert] ?? 0
    if (Object.keys(f).length) style.font = f
    if (fill !== undefined) style.fill = fill ? { color: { rgb: fill } } : { none: true }
    if (locked !== (start.protection?.locked !== false) || hidden !== (start.protection?.hidden === true)) style.protection = { locked, hidden }
    const params: Record<string, unknown> = {}
    if (Object.keys(style).length) params.style = style
    // Each edge's colour as a colour object.
    if (edges.length) params.edges = edges.map((edge) => ({ ...edge, color: { rgb: edge.color } }))
    if (merge) params.merge = true
    close()
    if (Object.keys(params).length) await run('format.set', params)
  }
  const preset = (name: string) => {
    if (name === 'none') {
      setEdges([{ preset: 'none', style: line, color: lineColor }])
      setDrawn(Object.fromEntries(EDGES.map((edge) => [edge, false])))
      return
    }
    setEdges((was) => [...was.filter((e) => e.preset !== 'none'), { preset: name, style: line, color: lineColor }])
    const on: Edge[] = name === 'outside' ? ['top', 'bottom', 'left', 'right'] : ['insideHorizontal', 'insideVertical']
    setDrawn((was) => ({ ...was, ...Object.fromEntries(on.map((edge) => [edge, true])) }))
  }
  const toggleEdge = (edge: Edge) => {
    const on = !drawn[edge]
    setDrawn((was) => ({ ...was, [edge]: on }))
    // An edge turned off is drawn with no line.
    setEdges((was) => [...was, { preset: edge, style: on ? line : 'none', color: lineColor }])
  }

  const decimalsField = (
    <label className="sheet-dialog-row">
      <span>{t('fcDecimals')}</span>
      <TextInput type="number" min={0} max={30} width={74} value={decimals} onChange={(event) => setDecimals(Math.max(0, Math.min(30, Math.round(Number(event.target.value) || 0))))} data-testid="fc-decimals" />
    </label>
  )
  const list = (codes: string[]) => (
    <ListBox
      className="sheet-function-list sheet-fc-list"
      label={t('fcType')}
      rows={codes.map((item) => ({ key: item, label: item, data: { code: item } }))}
      selected={[code]}
      onSelect={([item]) => item && setListed(item)}
      testId="fc-list"
    />
  )

  return (
    <Modal open onOpenChange={(open) => (open ? undefined : close())}>
      <ModalContent size="lg" dismissible={false} aria-describedby={undefined} onCloseAutoFocus={(event) => event.preventDefault()} data-testid="sheet-format-cells">
        <ModalHeader>
          <ModalTitle>{t('formatCellsTitle')}</ModalTitle>
        </ModalHeader>
        <ModalBody>
          <Tabs className="sheet-fc-tabs" items={TABS.map((id) => ({ key: id, label: t(`fcTab:${id}`), testId: `fc-tab-${id}` }))} activeKey={tab} onChange={(key) => setTab(key as Tab)} panelId={pages} />
          <div className="sheet-fc-page" role="tabpanel" id={pages} aria-labelledby={tabIdOf(pages, tab)} data-testid={`fc-page-${tab}`}>
            {tab === 'number' ? (
              <div className="sheet-fc-number">
                <ListBox
                  className="sheet-function-list sheet-fc-categories"
                  label={t('fcCategory')}
                  rows={CATEGORIES.map((id) => ({ key: id, label: t(`fcCat:${id}`), testId: `fc-cat-${id}` }))}
                  selected={[category]}
                  onSelect={([id]) => id && setCategory(id as Category)}
                  testId="fc-categories"
                />
                <div className="sheet-dialog-form">
                  <div className="sheet-dialog-row">
                    <span>{t('fcSample')}</span>
                    <output className="sheet-fc-sample" data-testid="fc-sample">
                      {sample}
                    </output>
                  </div>
                  {category === 'number' ? (
                    <>
                      {decimalsField}
                      <Checkbox label={t('fcThousands')} checked={thousands} onChange={setThousands} testId="fc-thousands" />
                      <Checkbox label={t('fcRedNegative')} checked={redNegative} onChange={setRedNegative} testId="fc-red-negative" />
                    </>
                  ) : null}
                  {category === 'currency' || category === 'accounting' ? (
                    <>
                      {decimalsField}
                      <label className="sheet-dialog-row">
                        <span>{t('fcSymbol')}</span>
                        <Select value={symbol} onChange={(event) => setSymbol(event.target.value)} data-testid="fc-symbol">
                          {SYMBOLS.map((item) => (
                            <option key={item} value={item}>
                              {item || t('fcNoSymbol')}
                            </option>
                          ))}
                        </Select>
                      </label>
                    </>
                  ) : null}
                  {category === 'percent' || category === 'scientific' ? decimalsField : null}
                  {category === 'date' ? list(DATES) : null}
                  {category === 'time' ? list(TIMES) : null}
                  {category === 'fraction' ? list(FRACTIONS) : null}
                  {category === 'custom' ? (
                    <>
                      <label className="sheet-dialog-row">
                        <span>{t('fcType')}</span>
                        <TextInput value={custom} spellCheck={false} onChange={(event) => setCustom(event.target.value)} data-testid="fc-code" />
                      </label>
                      <ListBox
                        className="sheet-function-list sheet-fc-list"
                        label={t('fcType')}
                        rows={CUSTOM.map((item) => ({ key: item, label: item }))}
                        selected={[custom]}
                        onSelect={([item]) => item && setCustom(item)}
                      />
                    </>
                  ) : null}
                  <div className="sheet-fc-note" data-testid="fc-format">
                    {code === 'General' ? t('fcGeneralCode') : code}
                  </div>
                </div>
              </div>
            ) : null}
            {tab === 'alignment' ? (
              <div className="sheet-dialog-form">
                <label className="sheet-dialog-row">
                  <span>{t('fcHorizontal')}</span>
                  <Select value={h} onChange={(event) => setH(event.target.value)} data-testid="fc-h">
                    {H_ALIGN.map((item) => (
                      <option key={item} value={item}>
                        {t(`fcH:${labelOf(item)}`)}
                      </option>
                    ))}
                  </Select>
                </label>
                <label className="sheet-dialog-row">
                  <span>{t('fcVertical')}</span>
                  <Select value={v} onChange={(event) => setV(event.target.value)} data-testid="fc-v">
                    {V_ALIGN.map((item) => (
                      <option key={item} value={item}>
                        {t(`fcV:${labelOf(item)}`)}
                      </option>
                    ))}
                  </Select>
                </label>
                <label className="sheet-dialog-row">
                  <span>{t('fcIndent')}</span>
                  <TextInput type="number" min={0} max={15} width={74} value={indent} onChange={(event) => setIndent(Math.max(0, Math.min(15, Math.round(Number(event.target.value) || 0))))} data-testid="fc-indent" />
                </label>
                <label className="sheet-dialog-row">
                  <span>{t('fcRotation')}</span>
                  <TextInput type="number" min={-90} max={90} width={74} value={rotation} onChange={(event) => setRotation(Math.round(Number(event.target.value) || 0))} data-testid="fc-rotation" />
                </label>
                <Checkbox label={t('fcWrap')} checked={wrap} onChange={setWrap} testId="fc-wrap" />
                <Checkbox label={t('fcShrink')} checked={shrink} onChange={setShrink} testId="fc-shrink" />
                <Checkbox label={t('fcMerge')} checked={merge} onChange={setMerge} testId="fc-merge" />
              </div>
            ) : null}
            {tab === 'font' ? (
              <div className="sheet-dialog-form">
                <label className="sheet-dialog-row">
                  <span>{t('fcFont')}</span>
                  <Select value={font} onChange={(event) => setFont(event.target.value)} data-testid="fc-font">
                    {[...(font && !FONTS.some((item) => item.name === font) ? [font] : []), ...FONTS.map((item) => item.name)].map((name) => (
                      <option key={name} value={name}>
                        {name}
                      </option>
                    ))}
                  </Select>
                </label>
                <label className="sheet-dialog-row">
                  <span>{t('fcFontStyle')}</span>
                  <Select
                    value={`${bold ? 'b' : ''}${italic ? 'i' : ''}`}
                    onChange={(event) => {
                      setBold(event.target.value.includes('b'))
                      setItalic(event.target.value.includes('i'))
                    }}
                    data-testid="fc-font-style"
                  >
                    <option value="">{t('fcRegular')}</option>
                    <option value="i">{t('fcItalic')}</option>
                    <option value="b">{t('fcBold')}</option>
                    <option value="bi">{t('fcBoldItalic')}</option>
                  </Select>
                </label>
                <label className="sheet-dialog-row">
                  <span>{t('fcSize')}</span>
                  <TextInput list="sheet-fc-sizes" width={82} value={size} onChange={(event) => setSize(Number(event.target.value) || size)} data-testid="fc-size" />
                  <datalist id="sheet-fc-sizes">
                    {SIZES.map((item) => (
                      <option key={item} value={item} />
                    ))}
                  </datalist>
                </label>
                <label className="sheet-dialog-row">
                  <span>{t('fcUnderline')}</span>
                  <Select value={underline} onChange={(event) => setUnderline(event.target.value)} data-testid="fc-underline">
                    {UNDERLINES.map((item) => (
                      <option key={item} value={item}>
                        {t(`fcU:${labelOf(item)}`)}
                      </option>
                    ))}
                  </Select>
                </label>
                <div className="sheet-dialog-row">
                  <span>{t('fcColor')}</span>
                  <DialogColor value={fontColor} onChange={setFontColor} none={t('colorAutomatic')} testId="fc-font-color" />
                </div>
                <Checkbox label={t('fcStrike')} checked={strike} onChange={setStrike} testId="fc-strike" />
                <Checkbox label={t('fcSuper')} checked={vert === 'superscript'} onChange={(checked) => setVert(checked ? 'superscript' : 'baseline')} testId="fc-super" />
                <Checkbox label={t('fcSub')} checked={vert === 'subscript'} onChange={(checked) => setVert(checked ? 'subscript' : 'baseline')} testId="fc-sub" />
                <div
                  className="sheet-fc-preview"
                  data-testid="fc-preview"
                  style={{
                    fontFamily: FONTS.find((item) => item.name === font)?.css ?? font,
                    fontWeight: bold ? 700 : 400,
                    fontStyle: italic ? 'italic' : 'normal',
                    fontSize: Math.min(36, size * 1.33),
                    color: fontColor ?? undefined,
                    textDecoration: `${underline !== 'none' ? 'underline' : ''} ${strike ? 'line-through' : ''}`.trim() || 'none',
                  }}
                >
                  {t('fcPreviewText')}
                </div>
              </div>
            ) : null}
            {tab === 'border' ? (
              <div className="sheet-dialog-form">
                <div className="sheet-dialog-row">
                  <span>{t('fcPresets')}</span>
                  <Button variant="secondary" onClick={() => preset('none')} data-testid="fc-border-none">
                    {t('fcBorderNone')}
                  </Button>
                  <Button variant="secondary" onClick={() => preset('outside')} data-testid="fc-border-outside">
                    {t('fcBorderOutside')}
                  </Button>
                  <Button variant="secondary" onClick={() => preset('inside')} data-testid="fc-border-inside">
                    {t('fcBorderInside')}
                  </Button>
                </div>
                <div className="sheet-dialog-row">
                  <span>{t('fcBorderEdges')}</span>
                  <span className="sheet-fc-edges">
                    {EDGES.map((edge) => (
                      <Button key={edge} variant="secondary" aria-pressed={drawn[edge] === true} onClick={() => toggleEdge(edge)} data-testid={`fc-edge-${edge}`}>
                        {t(`fcEdge:${edge}`)}
                      </Button>
                    ))}
                  </span>
                </div>
                <label className="sheet-dialog-row">
                  <span>{t('fcLineStyle')}</span>
                  <Select value={line} onChange={(event) => setLine(event.target.value)} data-testid="fc-line-style">
                    {LINES.map((item) => (
                      <option key={item} value={item}>
                        {t(`fcLine:${item}`)}
                      </option>
                    ))}
                  </Select>
                </label>
                <div className="sheet-dialog-row">
                  <span>{t('fcColor')}</span>
                  <DialogColor value={lineColor} onChange={(color) => setLineColor(color ?? '#000000')} none={t('colorAutomatic')} testId="fc-line-color" />
                </div>
                <div className="sheet-fc-border-preview" data-testid="fc-border-preview">
                  <span
                    style={{
                      borderTop: drawn.top ? `2px solid ${lineColor}` : undefined,
                      borderBottom: drawn.bottom ? `2px solid ${lineColor}` : undefined,
                      borderLeft: drawn.left ? `2px solid ${lineColor}` : undefined,
                      borderRight: drawn.right ? `2px solid ${lineColor}` : undefined,
                    }}
                  >
                    {t('fcText')}
                  </span>
                </div>
              </div>
            ) : null}
            {tab === 'fill' ? (
              <div className="sheet-dialog-form">
                <Button variant="ghost" className="sheet-color-none" onClick={() => setFill(null)} data-testid="fc-fill-none">
                  {t('fcNoColor')}
                </Button>
                <ColorGrid onPick={(color) => setFill(color.toUpperCase())} testId="fc-fill-colors" />
                <div className="sheet-dialog-row">
                  <span>{t('colorMore')}</span>
                  <DialogColor value={fill ?? undefined} onChange={(color) => setFill(color ?? null)} none={t('fcNoColor')} testId="fc-fill-more" />
                </div>
                <div className="sheet-dialog-row">
                  <span>{t('fcSample')}</span>
                  <span className="sheet-fc-swatch" style={{ background: fill ?? (fill === null ? '#FFFFFF' : (hexOf(start.fill?.color) ?? '#FFFFFF')) }} data-testid="fc-fill-sample" data-color={fill ?? ''} />
                </div>
              </div>
            ) : null}
            {tab === 'protection' ? (
              <div className="sheet-dialog-form">
                <Checkbox label={t('fcLocked')} checked={locked} onChange={setLocked} testId="fc-locked" />
                <Checkbox label={t('fcHidden')} checked={hidden} onChange={setHidden} testId="fc-hidden" />
                <p className="sheet-fc-note">{t('fcProtectionNote')}</p>
              </div>
            ) : null}
          </div>
        </ModalBody>
        <ModalFooter className="sheet-dialog-actions">
          <Button variant="secondary" onClick={close} data-testid="fc-cancel">
            {t('cancel')}
          </Button>
          <Button variant="primary" onClick={() => void ok()} data-testid="fc-ok">
            {t('ok')}
          </Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  )
}
