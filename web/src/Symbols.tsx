import { useEffect, useId, useMemo, useState, type CSSProperties, type KeyboardEvent as ReactKeyboardEvent } from 'react'
import { Button, MenuItem, MenuSeparator, Modal, ModalBody, ModalContent, ModalFooter, ModalHeader, ModalTitle, RibbonGroup, RibbonMenu, Select, TextInput, readKitStore, useKitEditor, useReadOnly, writeKitStore } from '@kition/sdk/editor'
import { OmegaIcon } from '@kition/tessera/icons/react'
import { Gallery, ListBox, Tabs, tabIdOf, type GalleryItem } from '@kition/tessera/ui'
import { FONTS, backToGrid } from './sheet'

/**
 * Insert › 符号: a panel of the symbols used last and the
 * common symbols (5 rows of 8) over 「更多符号…」, which opens the Symbol dialog (符号 and 特殊字符
 * tabs, a name search, the font and the Unicode subset, the grid, the symbols used last, the
 * character's code and name). A symbol goes in at the caret of what is being typed (the cell, a
 * shape's text); with nothing typed, after the active cell's text with the cell left open
 * (`symbol.insert`, which the editor's engine routes so).
 */

/** The common symbols, row by row (the first two rows as the case sheet lists them; ours after). */
export const COMMON_SYMBOLS = [
  ['＋', '−', '×', '÷', '±', '≡', '≠', '≈'],
  ['≤', '≥', '‰', '¼', '½', 'α', 'β', 'θ'],
  ['℃', '°', '√', '∞', '∑', 'π', 'Ω', 'μ'],
  ['←', '→', '↑', '↓', '①', '②', '③', '№'],
  ['©', '®', '™', '§', '※', '□', '☑', '☒'],
]
/** How many symbols 最近使用符号 keeps (two rows). */
export const RECENT_SYMBOLS = 16

/** The special characters, with their usual names (the 特殊字符 tab). */
const SPECIAL: Array<[string, string]> = [
  ['—', 'specialEmDash'],
  ['–', 'specialEnDash'],
  ['‑', 'specialNbHyphen'],
  [' ', 'specialEmSpace'],
  [' ', 'specialEnSpace'],
  [' ', 'specialQuarterSpace'],
  [' ', 'specialNbSpace'],
  ['©', 'specialCopyright'],
  ['®', 'specialRegistered'],
  ['™', 'specialTrademark'],
  ['§', 'specialSection'],
  ['¶', 'specialParagraph'],
  ['…', 'specialEllipsis'],
  ['‘', 'specialSingleOpen'],
  ['’', 'specialSingleClose'],
  ['“', 'specialDoubleOpen'],
  ['”', 'specialDoubleClose'],
  ['°', 'specialDegree'],
  ['℃', 'specialCelsius'],
  ['‰', 'specialPerMille'],
  ['±', 'specialPlusMinus'],
  ['×', 'specialTimes'],
  ['÷', 'specialDivide'],
  ['√', 'specialRoot'],
  ['∞', 'specialInfinity'],
  ['≈', 'specialAlmostEqual'],
  ['≠', 'specialNotEqual'],
  ['≤', 'specialLessEqual'],
  ['≥', 'specialGreaterEqual'],
  ['€', 'specialEuro'],
  ['¥', 'specialYuan'],
  ['£', 'specialPound'],
  ['№', 'specialNumero'],
]

const recentSymbols = () => readKitStore<string[]>('sheet', 'recentSymbols', (raw) => (Array.isArray(raw) && raw.every((item) => typeof item === 'string') ? (raw as string[]) : undefined)) ?? []
/** Puts `symbol` first among the symbols used last (once, at most `RECENT_SYMBOLS`). */
const rememberSymbol = (symbol: string) => writeKitStore('sheet', 'recentSymbols', [symbol, ...recentSymbols().filter((item) => item !== symbol)].slice(0, RECENT_SYMBOLS))

/** Puts a symbol in (and among those used last); the keyboard goes back to the grid. */
function useInsertSymbol(refocus = true) {
  const { run } = useKitEditor()
  return (symbol: string) => {
    rememberSymbol(symbol)
    const done = run('symbol.insert', { char: symbol })
    return refocus ? done.finally(backToGrid) : done
  }
}

/** Insert › 符号: the panel under its button. */
export function SymbolGroup() {
  const { enabled, phrase: p } = useKitEditor()
  const readOnly = useReadOnly()
  return (
    <RibbonGroup label={p('Symbols')} icon={OmegaIcon}>
      <RibbonMenu icon={OmegaIcon} label={p('Symbol')} size="large" primary testId="sheet-symbol" disabled={readOnly || !enabled('symbol.insert')}>
        <SymbolPanel />
      </RibbonMenu>
    </RibbonGroup>
  )
}

/** The panel's symbols: 8 to a row, each a menu row that puts its symbol in. */
const PANEL_COLUMNS = 8
const PANEL_CELL = { width: 29, height: 28 }

function SymbolPanel() {
  const { t } = useKitEditor()
  const insert = useInsertSymbol()
  const recent = useMemo(recentSymbols, [])
  const cells = (symbols: string[], testId: string): GalleryItem[] => symbols.map((symbol) => ({ key: symbol, glyph: symbol, label: symbol, testId, data: { symbol } }))
  const grid = (label: string, symbols: string[], itemTestId: string, testId: string, className?: string) => (
    <Gallery
      label={label}
      cellRole="menuitem"
      columns={PANEL_COLUMNS}
      cellSize={PANEL_CELL}
      tooltip="none"
      items={cells(symbols, itemTestId)}
      onPick={(symbol) => void insert(symbol)}
      className={className ? `sheet-symbol-grid ${className}` : 'sheet-symbol-grid'}
      testId={testId}
    />
  )
  return (
    <div className="sheet-symbol-panel" data-testid="sheet-symbol-panel">
      <div className="sheet-symbol-heading" data-testid="sheet-symbol-recent-title">
        {t('symbolRecent')}
      </div>
      {grid(t('symbolRecent'), recent, 'sheet-symbol-recent-item', 'sheet-symbol-recent', 'sheet-symbol-recent')}
      <div className="sheet-symbol-heading" data-testid="sheet-symbol-common-title">
        {t('symbolCommon')}
      </div>
      {grid(t('symbolCommon'), COMMON_SYMBOLS.flat(), 'sheet-symbol-item', 'sheet-symbol-common')}
      <MenuSeparator />
      <MenuItem icon={OmegaIcon} label={t('symbolMore')} onSelect={() => openSymbolDialog()} testId="sheet-symbol-more" />
    </div>
  )
}

let opened = 0
const listeners = new Set<(count: number) => void>()
/** Opens the Symbol dialog (Insert › 符号 › 更多符号…). */
export const openSymbolDialog = () => {
  opened += 1
  for (const listener of listeners) listener(opened)
}

type Names = { names: Map<number, string>; subsets: Array<{ id: string; zh: string; en: string; chars: string[] }> }
let names: Promise<Names> | null = null
/** The subsets' characters and their Unicode names, loaded once when the dialog first opens. */
const loadNames = () => {
  names ??= import('./symbolNames').then(({ NAMES, SUBSETS }) => {
    const map = new Map<number, string>()
    for (const line of NAMES.split('\n')) {
      const space = line.indexOf(' ')
      if (space > 0) map.set(parseInt(line.slice(0, space), 16), line.slice(space + 1))
    }
    const subsets = SUBSETS.map((s) => {
      const chars: string[] = []
      for (let cp = s.from; cp <= s.to; cp += 1) if (map.has(cp)) chars.push(String.fromCodePoint(cp))
      return { id: s.id, zh: s.zh, en: s.en, chars }
    })
    return { names: map, subsets }
  })
  return names
}

/** The dialog's grid: 16 columns of cells this size. */
const COLUMNS = 16
const DIALOG_CELL = { width: 27, height: 28 }
const code = (symbol: string) => (symbol.codePointAt(0) ?? 0).toString(16).toUpperCase().padStart(4, '0')

/**
 * The Symbol dialog (符号): the 符号 tab (a search by name on Enter, the font the grid shows
 * the symbols in, the Unicode subset, a grid of 16 columns, the symbols used last, the chosen
 * symbol's code and name) and the 特殊字符 tab (named characters). A click chooses a symbol, a
 * double-click or 插入 puts it in; the dialog stays open until 关闭 or its ×.
 */
export function SymbolDialog() {
  const { t } = useKitEditor()
  // In the dialog the keyboard stays there; it goes back to the grid when the dialog closes.
  const insert = useInsertSymbol(false)
  const [count, setCount] = useState(opened)
  const [shown, setShown] = useState(false)
  const [tab, setTab] = useState<'symbols' | 'special'>('symbols')
  const [data, setData] = useState<Names | null>(null)
  const [font, setFont] = useState('')
  const [subset, setSubset] = useState('basicLatin')
  const [typed, setTyped] = useState('')
  const [search, setSearch] = useState('')
  const [chosen, setChosen] = useState<string | null>(null)
  const [recent, setRecent] = useState<string[]>([])
  const pages = useId()
  useEffect(() => {
    listeners.add(setCount)
    return () => {
      listeners.delete(setCount)
    }
  }, [])
  useEffect(() => {
    if (count === 0) return
    setShown(true)
    setTab('symbols')
    setFont('')
    setSubset('basicLatin')
    setTyped('')
    setSearch('')
    setChosen(null)
    setRecent(recentSymbols())
    void loadNames().then(setData)
  }, [count])
  const subsetName = (s: { zh: string; en: string }) => (t('symbolSubsetNames') === 'zh' ? s.zh : s.en)
  const grid = useMemo(() => {
    if (!data) return []
    const query = search.trim().toLowerCase()
    if (query) {
      const found: string[] = []
      for (const s of data.subsets) for (const ch of s.chars) if (data.names.get(ch.codePointAt(0) ?? 0)?.toLowerCase().includes(query)) found.push(ch)
      return found
    }
    return data.subsets.find((s) => s.id === subset)?.chars ?? []
  }, [data, subset, search])
  const special = useMemo(() => {
    const query = search.trim().toLowerCase()
    return SPECIAL.filter(([ch, key]) => !query || t(key).toLowerCase().includes(query) || (data?.names.get(ch.codePointAt(0) ?? 0)?.toLowerCase().includes(query) ?? false))
  }, [search, data, t])
  if (!shown) return null
  const close = () => setShown(false)
  const put = async (symbol: string | null) => {
    if (!symbol) return
    await insert(symbol)
    setRecent(recentSymbols())
  }
  const css = FONTS.find((f) => f.name === font)?.css
  const nameOf = (symbol: string) => data?.names.get(symbol.codePointAt(0) ?? 0) ?? ''
  const searchKey = (event: ReactKeyboardEvent<HTMLInputElement>) => {
    if (event.key !== 'Escape') event.stopPropagation()
    if (event.key === 'Enter') {
      event.preventDefault()
      setSearch(typed)
    }
  }
  const glyphStyle: CSSProperties | undefined = css ? { fontFamily: css } : undefined
  // A click chooses a symbol, a double-click puts it in; each cell is named (and titled) by its
  // Unicode name.
  const symbolGrid = (label: string, symbols: string[], itemTestId: string, testId: string, className: string) => (
    <Gallery
      label={label}
      columns={COLUMNS}
      cellSize={DIALOG_CELL}
      gap={1}
      selected={chosen}
      items={symbols.map((symbol) => ({ key: symbol, glyph: symbol, label: nameOf(symbol) || symbol, style: glyphStyle, testId: itemTestId, data: { symbol } }))}
      onPick={setChosen}
      onActivate={(symbol) => void put(symbol)}
      className={className}
      testId={testId}
    />
  )
  return (
    <Modal open onOpenChange={(open) => (open ? undefined : close())}>
      <ModalContent size="lg" dismissible={false} aria-describedby={undefined} onCloseAutoFocus={(event) => { event.preventDefault(); backToGrid() }} data-testid="sheet-symbol-dialog">
        <ModalHeader>
          <ModalTitle>{t('symbolTitle')}</ModalTitle>
        </ModalHeader>
        <ModalBody>
          <Tabs
            className="sheet-fc-tabs"
            items={(['symbols', 'special'] as const).map((id) => ({ key: id, label: t(id === 'symbols' ? 'symbolTabSymbols' : 'symbolTabSpecial'), testId: `sheet-symbol-tab-${id}` }))}
            activeKey={tab}
            onChange={(key) => setTab(key as typeof tab)}
            panelId={pages}
          />
          <div className="sheet-symbol-controls">
            <TextInput
              className="sheet-symbol-search"
              type="search"
              value={typed}
              placeholder={t('symbolSearch')}
              aria-label={t('symbolSearch')}
              onChange={(event) => {
                setTyped(event.target.value)
                if (!event.target.value) setSearch('')
              }}
              onKeyDown={searchKey}
              data-testid="sheet-symbol-search"
            />
            <span className="sheet-dialog-row">
              <span>{t('symbolFont')}</span>
              <Select value={font} onChange={(event) => setFont(event.target.value)} data-testid="sheet-symbol-font">
                <option value="">{t('symbolNormalText')}</option>
                {FONTS.map((f) => (
                  <option key={f.name} value={f.name}>
                    {f.name}
                  </option>
                ))}
              </Select>
            </span>
            <span className="sheet-dialog-row">
              <span>{t('symbolSubset')}</span>
              <Select value={subset} disabled={!data || tab !== 'symbols'} onChange={(event) => {
                setSubset(event.target.value)
                setSearch('')
                setTyped('')
              }} data-testid="sheet-symbol-subset">
                {(data?.subsets ?? [{ id: 'basicLatin', zh: '基本拉丁字母', en: 'Basic Latin' }]).map((s) => (
                  <option key={s.id} value={s.id}>
                    {subsetName(s)}
                  </option>
                ))}
              </Select>
            </span>
          </div>
          <div role="tabpanel" id={pages} aria-labelledby={tabIdOf(pages, tab)}>
            {tab === 'symbols' ? (
              symbolGrid(t('symbolTabSymbols'), grid, 'sheet-symbol-grid-item', 'sheet-symbol-grid', 'sheet-symbol-dialog-grid')
            ) : (
              <ListBox
                className="sheet-symbol-special"
                label={t('symbolTabSpecial')}
                rows={special.map(([symbol, key]) => ({
                  key: symbol,
                  label: t(key),
                  lead: (
                    <span className="sheet-symbol-special-char" style={glyphStyle}>
                      {symbol.trim() ? symbol : '·'}
                    </span>
                  ),
                  testId: 'sheet-symbol-special-item',
                  data: { symbol },
                }))}
                selected={chosen && special.some(([symbol]) => symbol === chosen) ? [chosen] : []}
                onSelect={([symbol]) => symbol && setChosen(symbol)}
                onActivate={(symbol) => void put(symbol)}
                testId="sheet-symbol-special"
              />
            )}
          </div>
          <div className="sheet-symbol-heading">{t('symbolRecentDialog')}</div>
          {symbolGrid(t('symbolRecentDialog'), recent, 'sheet-symbol-dialog-recent-item', 'sheet-symbol-dialog-recent', 'sheet-symbol-dialog-grid sheet-symbol-recent')}
          <div className="sheet-symbol-info" data-testid="sheet-symbol-info">
            <span data-testid="sheet-symbol-name">{chosen ? nameOf(chosen) : ''}</span>
            <span>
              {t('symbolCode')}
              <output data-testid="sheet-symbol-code">{chosen ? code(chosen) : ''}</output>
            </span>
            <span data-testid="sheet-symbol-from">{t('symbolFrom')}</span>
          </div>
        </ModalBody>
        <ModalFooter className="sheet-dialog-actions">
          <Button variant="primary" disabled={!chosen} onClick={() => void put(chosen)} data-testid="sheet-symbol-insert">
            {t('symbolInsert')}
          </Button>
          <Button variant="secondary" onClick={close} data-testid="sheet-symbol-close">
            {t('symbolClose')}
          </Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  )
}
