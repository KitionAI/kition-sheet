import { SheetCollaboration } from './Collaboration'
import { agentLeaseScope, useLeaseMoves, useLeasedSession } from './leases'
import { useAssetGuard, useSheetAssets } from './assets'
import type { WorkbookAssets } from './assetStore'
import { OwnCopy } from './ownCopy'
import { pictureIn, pictureInItems, type Picture } from './pastePicture'
import { useSheetViewState, type Camera, type SheetPage, type SheetViewStateKeeper } from './viewState'
import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from 'react'
import {
  CommandTab,
  ChartDesignGroups,
  ChartInsertMenu,
  DrawingFormatGroup,
  RibbonGroup,
  DrawingInsertGroup,
  InkGroup,
  KitDocumentCanvas,
  KitEditorProvider,
  EditorFrame,
  createKitStrings,
  fileTab,
  readKitStore,
  RibbonButton,
  toast,
  writeKitStore,
  useEngineTools,
  useKitEditorState,
  useKitSession,
  type CommentsOptions,
  type ExportOptions,
  type FrameTab,
  type HostConnection,
  type KitCanvasHandle,
  type KitTool,
  type Phrases,
  type RasterPins,
  type RasterView,
} from '@kition/base/editor'
import { ChartColumnIcon as ChartColumn, MessageSquarePlusIcon as MessageSquarePlus, ShieldCheckIcon, SquareFunctionIcon as FunctionSquare } from '@kition/tessera/icons/react'
import kitManifest from '../../kit.json'
import { engineManifest } from './engine'
import { repaintFor, type Drawn, type Handed } from './repaint'
import { CATALOGS, localizeError } from './strings'
import { LOSS_NOTICE_MS, lossNotice } from './lossNotice'
import { describe, type SelectionStats } from './sheet'
import { FormulaBar } from './FormulaBar'
import { SheetTabs } from './SheetTabs'
import { SheetDialogs, askConfirm, askInsertCells, openUnhideSheets, tell } from './SheetDialogs'
import { FilterMenu, openFilterMenu, type FilterAsk } from './FilterMenu'
import { FormulaErrorNote, ValidationAlert, ValidationDialog, ValidationOverlay, askValidation, openValidationDialog, openValidationList, type ValidationAsk } from './Validation'
import { FormatCellsDialog, openFormatCells } from './FormatCells'
import { TableDesignTab, TableStyleDialogs } from './TableStyles'
import { PivotPanel, usePivot } from './PivotPanel'
import { PivotFilterDialog } from './PivotFilter'
import { askingForSeries } from './ribbon/chartWindows'
import { HomeTab } from './ribbon/HomeTab'
import { OFF_RIBBON } from './ribbon/offRibbon'
import { PivotAnalyzeTab, PivotDesignTab } from './ribbon/PivotTabs'
import { useRibbonWindows } from './ribbon/useRibbonWindows'
import { ViewTab } from './ribbon/ViewTab'
import { InsertFunctionDialog, openInsertFunction } from './InsertFunction'
import { AnswerDialog } from './AnswerDialog'
import { AskDialog } from './AskDialog'
import { GoToDialog, openGoTo } from './GoTo'
import { useSheetFind } from './FindOptions'
import { COPY_ROWS, copyRows, writeCopy } from './exportFile'
import { SortDialog, openSortDialog } from './SortDialog'
import { PasteSpecialDialog, openPasteSpecial } from './PasteSpecial'
import { backToGrid } from './sheet'
import { CommentMarkers, createViewStore, useCommentMarks } from './CommentMarks'
import { SheetScrollbars } from './SheetScrollbars'
import { CellFormulaHints } from './FormulaHints'
import { GridMenu, showGridMenu } from './LineMenus'
import { FocusCellButton } from './ViewControls'
import { usePendingToggle } from './pendingToggle'
import { SymbolDialog, SymbolGroup } from './Symbols'
import { useColorScheme } from './colorScheme'
import { gridInput, openWindow, takeKeyboardOnOpen, useKeyboardFallback } from './focus'
import { pressKey, type KeyContext } from './keys'
import { useCompositions, useInputAtCaret } from './inputMethod'
import { MAX_ZOOM, MIN_ZOOM, steppedCanvas, stepZoom, zoomKeepingCorner } from './zoom'
import { type ZoomActions } from './ribbon/ViewTab'
import { useSheetWheel } from './useSheetWheel'
import { edgeScrolling } from './edgeScroll'
import { bothDecorations, useCaret } from './caret'
import { useSteadyDecoration } from './steadyOverlays'

/** How long after a file opens its KDM state is made (the first frame is drawn by then). */
const PREPARE_AFTER_MS = 300

const TABS: Array<[string, string]> = [
  ['home', 'Home'],
  ['insert', 'Insert'],
  ['draw', 'Draw'],
  ['pageLayout', 'Page Layout'],
  ['formulas', 'Formulas'],
  ['data', 'Data'],
  ['review', 'Review'],
  ['view', 'View'],
]

/**
 * An agent's step that moves neither the engine's revision nor its `inspect()` (a cell read, the
 * agent selecting) does not repaint the grid, so the person's paint in progress lands. The engine
 * keeps that safe: every agent step that changes what the grid draws moves the revision
 * (`bindings/wasm/src/drawn.rs`, checked command by command by `tests/agent_paint.rs`). Its "paint
 * nothing" must not replace a repaint the person's edit still owes when React takes both in one
 * render: `repaintFor` (`src/repaint.ts`) sees to that.
 *
 * A workbook changed outside Kition opens with its stored KDM state whatever the file's stamp (Kit
 * UI protocol UI-R1): the engine records what the file changed as one `import` change onto the
 * KDM state (`open_with_kdm_state`), so the sheets, rows, columns and cells keep their object ids and
 * the history goes on (tests/reopen-changed.mjs).
 */
/** The keys the editor's own code handles that the frame would take otherwise (kit.json `ui.keys`, CM-T4). */
const OWN_KEYS = kitManifest.ui.keys.map(({ key, platform }) => ({ key, platform: platform === 'mac' ? ('mac' as const) : ('other' as const) }))

/** What a paste carries: the clipboard's text and HTML (`null` when the browser gives the text
 * alone), or a picture when it has no text. */
type Pasted = { text: string; html: string | null; picture: Picture | null }

/** The status bar's zoom presets (the choices of its percentage's menu). */
const ZOOM_PRESETS = [0.5, 0.75, 1, 1.25, 1.5, 2]

const SESSION = { agentSkipsUnchangedPaint: true, agentLeaseScope } as const

export function App({ host: given, phrase }: { host: HostConnection; phrase: Phrases }) {
  const t = useMemo(() => createKitStrings(CATALOGS, given.init.locale), [given])
  // A workbook that does not open says why in the editor's language too: the host hears the
  // engine's English reason translated (kit-editor hands the host the engine's error as it is).
  // The workbook's own file waits for the pictures on their way, and is written whatever it lacks.
  const assets = useRef<WorkbookAssets | null>(null)
  const host = useMemo<HostConnection>(
    () => ({
      ...given,
      failed: (error: unknown) => given.failed(new Error(localizeError(phrase, t, error))),
      files: {
        ...given.files,
        write: (path, bytes, expected) => {
          const write = (taken: Uint8Array) => given.files.write(path, taken, expected)
          return assets.current ? assets.current.writeOwn(path, bytes, write) : write(bytes)
        },
      },
    }),
    [given, phrase, t],
  )
  const manifest = useMemo(() => engineManifest(host), [host])
  const moves = useLeaseMoves()
  // The person's view (viewState.ts), written after each save too.
  const keptView = useRef<SheetViewStateKeeper | null>(null)
  const viewState = useCallback(() => keptView.current?.current(), [])
  const opened = useAssetGuard(host, useLeasedSession(host, useKitSession(host, manifest, describe, { ...SESSION, remoteAxisMoves: moves.remoteAxisMoves, viewState }), moves, t), t, assets)
  useSheetAssets(host, opened, t, assets)
  // The canvas repaints what the session's changes taken together owe (`src/repaint.ts`): kit-editor
  // keeps only the last change's area, so a checkbox's press (repaint) and release (nothing more)
  // taken in one render repainted nothing.
  const handed = useRef<Handed | null>(null)
  const drawnNow = (): Drawn => ({ doc: opened.doc, revision: opened.info?.revision ?? 0, inspected: JSON.stringify(opened.info?.inspected ?? null) })
  // eslint-disable-next-line react-hooks/exhaustive-deps -- the info and the document come with the change
  const owed = useMemo(() => repaintFor(handed.current, opened.change, drawnNow()), [opened.change])
  // eslint-disable-next-line react-hooks/exhaustive-deps -- as above
  useLayoutEffect(() => { handed.current = { change: opened.change.revision, drawn: drawnNow() } }, [opened.change])
  // Going to a comment thread (the comments panel, a marker, the next or previous comment) shows
  // its cell even when the active cell does not move or the thread is on another sheet, which a
  // move of the active cell alone does not (below): the thread the person went to, by its id.
  const [wentTo, setWentTo] = useState<{ sheet: string; cell: string } | null>(null)
  // The editor shows why a workbook did not open in its own language too.
  const session = useMemo(() => {
    const shown = owed === opened.change ? opened : { ...opened, change: owed }
    const base = opened.failure ? { ...shown, failure: localizeError(phrase, t, opened.failure) } : shown
    const run: typeof base.run = (command, params, damage, options) => {
      const ran = base.run(command, params, damage, options)
      if (command === 'comment.goto' || command === 'comment.next' || command === 'comment.previous') {
        void ran
          .then((answer) => {
            const at = threadCell(answer)
            if (at) setWentTo(at)
          })
          .catch(() => undefined)
      }
      return ran
    }
    return { ...base, run }
  }, [opened, owed, phrase, t])
  // A command refused says why in the editor's language (the engine's messages are English).
  const whole = useKitEditorState(session, host, t, 'sheet', phrase, undefined, {
    report: (title, error) => toast('error', title, localizeError(phrase, t, error)),
  })
  // The ribbon, the menus, the palette and the shortcuts list these; an agent is offered its own list.
  const listed = useMemo(() => whole.commands.filter((command) => !OFF_RIBBON.has(command.id)), [whole.commands])
  // A picture is chosen in the host's own window: without one, Insert Picture is grey.
  const picks = host.init.capabilities.includes('pick-file')
  const offered = useCallback((id: string) => whole.enabled(id) && (picks || id !== 'image.insert'), [picks, whole.enabled])
  const asking = useMemo(() => askingForSeries(whole.run, whole.query, t), [whole.run, whole.query, t])
  const editor = { ...whole, commands: listed, enabled: offered, run: asking }
  const { byId, enabled, opens, run, setDialog } = editor
  useEffect(() => opens('edit.goTo', openGoTo), [opens])
  useEffect(() => opens('edit.findOptions', () => void run('edit.find')), [opens, run])

  // The theme commands accept empty calls, but opening a menu must leave the workbook as it is.
  useEffect(() => {
    const palette = byId.get('theme.set')?.schema?.name as { enum?: string[] } | undefined
    const openPalette = (id: 'theme.set' | 'theme.colors') => {
      const command = byId.get(id)
      if (command && enabled(id) && palette?.enum?.length) {
        setDialog({ ...command, schema: { name: { ...palette, enum: ['', ...palette.enum], required: true } } })
      }
    }
    const closeTheme = opens('theme.set', () => openPalette('theme.set'))
    const closeColors = opens('theme.colors', () => openPalette('theme.colors'))
    const closeFonts = opens('theme.fonts', () => {
      const command = byId.get('theme.fonts')
      if (command && enabled('theme.fonts')) {
        setDialog({ ...command, schema: { major: { type: 'string', required: true }, minor: { type: 'string', required: true } } })
      }
    })
    const closeEffects = opens('theme.effects', () => {
      if (enabled('theme.effects')) tell(phrase('Effects'), t('themeEffectsUnavailable'), 'sheet-theme-effects')
    })
    return () => {
      closeTheme()
      closeColors()
      closeFonts()
      closeEffects()
    }
  }, [byId, enabled, opens, phrase, setDialog, t])
  const { doc, change, state } = session
  useRibbonWindows(editor, state, t, phrase)
  // Escape cancels first (KitPointer 4.4): the select tool takes Escape only while the engine has
  // something for it to cancel (`escape`: typing in a cell or a shape, a gesture, a shape chosen to
  // draw, a selected object). Any other Escape is left untaken, so in Focus it leaves Focus.
  // `escape` is the engine's answer as last read: an Escape pressed right after a click or typing
  // that the engine has not answered yet (a shape just selected, text typed on it) would find it
  // stale and leave the shape's text unentered. Until the state read after such an event arrives,
  // Escape goes to the engine, which ignores it when there is nothing to cancel.
  const unanswered = useRef<number | null>(null)
  const revision = doc?.info.revision ?? 0
  const latestRevision = useRef(revision)
  latestRevision.current = revision
  if (unanswered.current !== null && revision > unanswered.current) unanswered.current = null
  useEffect(() => {
    const sent = (event: Event) => {
      const target = event.target
      const sink = target instanceof HTMLTextAreaElement && target.classList.contains('kui-text-sink')
      const canvas = target instanceof HTMLCanvasElement && target.closest('.kui-canvas') != null
      if (sink || canvas) unanswered.current = latestRevision.current
    }
    document.addEventListener('input', sent, true)
    document.addEventListener('pointerdown', sent, true)
    return () => {
      document.removeEventListener('input', sent, true)
      document.removeEventListener('pointerdown', sent, true)
    }
  }, [])
  const tools = useEngineTools(session.tool, doc != null, change, { initial: 'select', hostTools: {}, escapable: () => state?.escape === true || unanswered.current !== null })
  // Overlays that draw what is shown already draw nothing again (steadyOverlays.ts).
  const steadyTools = useSteadyDecoration(tools)
  const canvas = useRef<KitCanvasHandle>(null)
  // The frame's zoom steps keep the grid's top-left cell in place.
  const frameCanvas = useMemo(() => steppedCanvas(canvas), [])
  // The workbook just opened has the keyboard, once kit-editor's text input is there; a key that still finds the page's body is handed to it (focus.ts).
  useKeyboardFallback()
  useEffect(() => {
    if (!doc) return
    let frame = 0
    let tries = 0
    const take = () => {
      if (gridInput()) takeKeyboardOnOpen()
      else if (tries++ < 120) frame = window.requestAnimationFrame(take)
    }
    take()
    return () => window.cancelAnimationFrame(frame)
  }, [doc])
  // The workbook's KDM state is made once the file is open and drawn, not at the first entry, which
  // waited 2.6 s for it in a sheet of 100,000 cells. A workbook opened read-only is never entered
  // into: it makes no KDM state here, which its read-only session would take for an edit and refuse
  // with a "view only" notice before the person did anything.
  useEffect(() => {
    if (!doc || host.readOnly) return
    const timer = window.setTimeout(() => void editor.run('editor.prepareKdmState', {}).catch(() => undefined), PREPARE_AFTER_MS)
    return () => window.clearTimeout(timer)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per document opened
  }, [doc])
  // A sheet opens at its top-left cell at 1:1, as spreadsheets do, unless the person's kept view
  // says where they were (viewState.ts).
  const viewMemory = useRef<RasterView | null>({ x: 0, y: 0, zoom: 1 })
  const camera = useRef<Camera | null>(null)
  const [pages, setPages] = useState<SheetPage[] | null>(null)
  const sheetList = state?.sheets.join('\u0000')
  useEffect(() => {
    if (!doc) return
    let current = true
    void doc
      .invoke<string>('pages')
      .then((text) => current && setPages(JSON.parse(text) as SheetPage[]))
      .catch(() => current && setPages([]))
    return () => {
      current = false
    }
  }, [doc, sheetList])
  const kept = useSheetViewState({
    host,
    doc,
    pages,
    sheet: state?.sheet ?? null,
    active: state?.active ?? null,
    activate: (sheet) => editor.run('sheet.activate', { sheet }),
    select: (cell) => editor.run('select.set', { range: cell, active: cell }),
    camera: () => camera.current,
  })
  keptView.current = kept
  const [zoom, setZoom] = useState(1)
  const [tab, setTab] = useState('home')
  const reach = useRef({ doc, right: 0, bottom: 0 })
  const scrolled = useRef({ x: 0, y: 0, timer: 0 })
  // The workbook's comment threads on the grid (CommentMarks.tsx): the document's own on every host (Q3).
  const comments = useCommentMarks(doc)
  const views = useMemo(createViewStore, [])
  // Input methods compose in the cell being typed, their candidate window beside it (inputMethod.ts):
  // the text input sits at the caret, else at the active cell's bottom-left, where typing starts.
  useCompositions((command, params) => editor.run(command, params))
  const active = state?.activeRect
  // The caret of the cell being typed blinks over the rendered grid (caret.ts).
  const caret = useCaret(state?.editing ? state.caretRect : null, state?.caretColor)
  const gridDecoration = useMemo(() => bothDecorations(null, caret), [caret])
  useInputAtCaret(state?.caretRect ?? (active ? [active[0], active[1], active[0] + 1, active[3]] : null), views, doc?.pinned ?? null)
  const gridId = useId()
  // The overlays follow what the engine draws them from: the cell being typed, the highlight of the
  // selection's rows and columns, the frozen panes and the freeze being previewed, the marching
  // ants of the person's copy.
  const copied = state?.copied ? `${state.copied.sheet}!${state.copied.range}` : null
  useEffect(() => { tools.refresh() }, [state?.formulaText, doc?.info.width, doc?.info.height, state?.focusCell, state?.focusColor, state?.freeze.join(), state?.freezePreview?.join(), state?.freezeShift.join(), state?.formatPainter, copied, tools.refresh])

  // The system clipboard. A copy hands the clipboard the engine's answer while the key press is
  // still the person's (WebKit refuses a write once the engine has answered). A paste reads the
  // clipboard's HTML beside its text: another spreadsheet's table keeps its merged cells, the
  // line breaks in a cell and its formatting there, which its tab-separated text loses.
  // The copy goes as text and as an HTML table (formats, merged cells), which carries the
  // engine's own copy of the cells: another workbook pastes it as within one (checkboxes too).
  const ownCopy = useRef(new OwnCopy())
  const copy = async (cut: boolean) => {
    const answer = editor
      .run(cut ? 'edit.cut' : 'edit.copy', { html: true })
      .then((raw) => (raw ? (JSON.parse(raw) as { text?: string; html?: string }) : {}))
    const text = answer.then((copied) => copied.text ?? '')
    try {
      // Written before the engine answers (WebKit refuses a write once the key press is past).
      await navigator.clipboard.write([
        new ClipboardItem({
          'text/plain': text.then((plain) => new Blob([plain], { type: 'text/plain' })),
          'text/html': answer.then((copied) => new Blob([copied.html ?? ''], { type: 'text/html' })),
        }),
      ])
      ownCopy.current.wrote(Boolean((await answer).html))
    } catch {
      await navigator.clipboard.writeText(await text)
      ownCopy.current.wrote(false)
    }
  }
  // The selected text of the cell being typed (Cmd+C, Cmd+X while typing): plain text, written
  // while the key press is still the person's.
  const copyText = async (cut: boolean) => {
    const text = editor.run('editor.editText', { action: cut ? 'cut' : 'copy' }).then((raw) => (raw ? ((JSON.parse(raw) as { text?: string }).text ?? '') : ''))
    // With no text selected the clipboard keeps what it held (the write is refused).
    const blob = text.then((plain) => (plain ? new Blob([plain], { type: 'text/plain' }) : Promise.reject(new Error('no text selected'))))
    try {
      await navigator.clipboard.write([new ClipboardItem({ 'text/plain': blob })])
    } catch {
      const plain = await text
      if (plain) await navigator.clipboard.writeText(plain).catch(() => undefined)
    }
  }
  const readClipboard = async (): Promise<Pasted> => {
    try {
      const items = await navigator.clipboard.read()
      const read = async (type: string) => {
        const item = items.find((entry) => entry.types.includes(type))
        return item ? (await item.getType(type)).text() : ''
      }
      const text = await read('text/plain')
      const html = await read('text/html')
      return { text, html, picture: await pictureInItems(items, text, html) }
    } catch {
      return { text: await navigator.clipboard.readText(), html: null, picture: null }
    }
  }
  // A picture (and no text) on the clipboard goes in at the selected cell, its bytes into the
  // host's asset store (pastePicture.ts).
  const paste = async (from?: Pasted) => {
    const { text, html, picture } = from ?? (await readClipboard())
    if (picture) await editor.run('image.insert', { base64: picture.base64, mime: picture.mime })
    else await editor.run('edit.paste', { ...(text ? { text } : {}), ...ownCopy.current.pasted(text, html) })
  }
  const clipboard = async (action: 'cut' | 'copy' | 'paste') => {
    try {
      await (action === 'paste' ? paste() : copy(action === 'cut'))
    } catch (error) {
      // A browser that keeps the clipboard from a menu (WebKit, or a refused permission) still
      // pastes with the key: say so rather than the browser's own words.
      if (action === 'paste' && error instanceof DOMException && error.name === 'NotAllowedError') toast('error', t('pasteBlockedTitle'), t('pasteBlocked'))
      else toast('error', t('commandFailed'), error instanceof Error ? error.message : String(error))
    }
  }
  // Paste Special works on the sheet's own copy (the command's condition), not after a cut.
  const pasteSpecialOff = !editor.enabled('edit.pasteSpecial') || state?.copied?.cut === true
  const pasteSpecial = () => {
    if (!pasteSpecialOff) openPasteSpecial()
  }
  const pasteText = (text: string) => editor.run('editor.editText', { action: 'paste', text })
  const latest = useRef({ editing: false, paste, pasteText })
  latest.current = { editing: state?.editing === true, paste, pasteText }

  // Cmd/Ctrl+V where typing goes (the text sink) is left to the browser, whose paste event
  // carries the clipboard's HTML and text without asking for permission; the editor's shortcuts
  // do not see the key (they would prevent that event). Typing in a cell, its text goes in at the caret.
  useEffect(() => {
    const inSink = (target: EventTarget | null) => target instanceof HTMLTextAreaElement && target.classList.contains('kui-text-sink')
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (openWindow()) return
      const command = event.metaKey || event.ctrlKey
      // ⌃⌘V is Paste Special's (keys.ts), not a paste. Typing in a cell, the paste is the text's.
      if (!command || (event.metaKey && event.ctrlKey) || event.shiftKey || event.altKey || event.key.toLowerCase() !== 'v') return
      if (inSink(event.target)) {
        event.stopPropagation()
        return
      }
      // Focus elsewhere in the grid (a canvas, a button just clicked): the paste goes to the
      // grid's text sink, so the browser's own paste event carries the clipboard (a picture too)
      // instead of the engine pasting its own empty copy.
      const sink = document.querySelector<HTMLTextAreaElement>('textarea.kui-text-sink')
      if (sink && !(event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement || (event.target instanceof HTMLElement && event.target.isContentEditable))) {
        sink.focus({ preventScroll: true })
        event.stopPropagation()
      }
    }
    // A field of the editor's own (a dialog, the Name Box, the formula bar) keeps its paste; any
    // other target is the grid's. Kition Desktop's Edit > Paste (Cmd+V) is the system menu's:
    // the paste reaches whatever element has focus, which is not always the grid's text sink.
    const ownField = (target: EventTarget | null) =>
      target instanceof HTMLElement && !inSink(target) && (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement || target.isContentEditable)
    const onPaste = (event: ClipboardEvent) => {
      if (ownField(event.target) || openWindow() || !event.clipboardData) return
      event.preventDefault()
      // Typing in a cell: the clipboard's text goes in at the caret.
      if (latest.current.editing) {
        const text = event.clipboardData.getData('text/plain')
        if (text) void latest.current.pasteText(text)
        return
      }
      const data = event.clipboardData
      const text = data.getData('text/plain')
      const html = data.getData('text/html')
      pictureIn(data)
        .then((picture) => latest.current.paste({ text, html, picture }))
        .catch((error: unknown) => toast('error', t('commandFailed'), error instanceof Error ? error.message : String(error)))
    }
    // An image file dropped on the grid goes in at the selected cell, as a pasted one does.
    const onGrid = (event: DragEvent) => event.target instanceof Element && event.target.closest('.kui-canvas') != null
    const hasFiles = (event: DragEvent) => event.dataTransfer?.types.includes('Files') === true
    const onDragOver = (event: DragEvent) => {
      if (!onGrid(event) || !hasFiles(event) || !event.dataTransfer) return
      event.preventDefault()
      event.dataTransfer.dropEffect = 'copy'
    }
    const onDrop = (event: DragEvent) => {
      if (!onGrid(event) || !hasFiles(event) || !event.dataTransfer) return
      event.preventDefault()
      pictureIn(event.dataTransfer)
        .then((picture) => (picture ? latest.current.paste({ text: '', html: '', picture }) : undefined))
        .catch((error: unknown) => toast('error', t('commandFailed'), error instanceof Error ? error.message : String(error)))
    }
    // Away from this frame, another application may write the clipboard.
    const onBlur = () => ownCopy.current.leave()
    window.addEventListener('blur', onBlur)
    window.addEventListener('keydown', onKey, true)
    document.addEventListener('paste', onPaste, true)
    document.addEventListener('dragover', onDragOver, true)
    document.addEventListener('drop', onDrop, true)
    return () => {
      window.removeEventListener('blur', onBlur)
      window.removeEventListener('keydown', onKey, true)
      document.removeEventListener('paste', onPaste, true)
      document.removeEventListener('dragover', onDragOver, true)
      document.removeEventListener('drop', onDrop, true)
    }
  }, [t])

  // Each sheet keeps where it was scrolled: switching sheets shows the other sheet where it was
  // left (its top-left the first time), and switching back returns to the same place. The zoom
  // stays as it is. A renamed sheet keeps its place under its new name.
  const sheetViews = useRef(new Map<string, { x: number; y: number }>())
  const shown = useRef<{ sheet: string; sheets: string[] } | null>(null)
  // The kept camera is where the grid opens: set before the grid is drawn, and as the place of
  // the sheet it is on, which the workbook may show only once the grid is there.
  const placedFor = useRef<unknown>(null)
  if (kept.ready && placedFor.current !== doc) {
    placedFor.current = doc
    if (kept.camera) {
      viewMemory.current = { ...kept.camera }
      camera.current = { ...kept.camera }
      if (kept.cameraSheet) sheetViews.current.set(kept.cameraSheet, { x: kept.camera.x, y: kept.camera.y })
    }
  }
  useEffect(() => {
    if (!state) return
    const before = shown.current
    shown.current = { sheet: state.sheet, sheets: state.sheets }
    if (!before || before.sheet === state.sheet) return
    const renamed = before.sheets.length === state.sheets.length && !state.sheets.includes(before.sheet) && before.sheets.indexOf(before.sheet) === state.sheets.indexOf(state.sheet)
    if (renamed) {
      const place = sheetViews.current.get(before.sheet)
      sheetViews.current.delete(before.sheet)
      if (place) sheetViews.current.set(state.sheet, place)
      return
    }
    const place = sheetViews.current.get(state.sheet) ?? { x: 0, y: 0 }
    canvas.current?.panTo(place.x, place.y)
  }, [state?.sheet, state?.sheets])

  // Frozen panes that start at a scrolled view's top-left shift the grid by the rows and columns
  // above and left of it: the view moves with them, so the same cells stay in place.
  const shift = useRef<{ sheet: string; x: number; y: number } | null>(null)
  useEffect(() => {
    if (!state) return
    const [x, y] = state.freezeShift
    const before = shift.current
    shift.current = { sheet: state.sheet, x, y }
    if (!before || before.sheet !== state.sheet || (before.x === x && before.y === y)) return
    const view = views.get()
    if (view) canvas.current?.panTo(Math.max(0, view.x - (x - before.x)), Math.max(0, view.y - (y - before.y)))
  }, [state?.sheet, state?.freezeShift.join()])

  // An agent's View › Zoom (`view.zoom`, `view.zoomToSelection`) zooms the view; Zoom to
  // Selection shows the selection from its top-left.
  const zoomAsked = useRef(0)
  const selectionZoom = useRef(false)
  useEffect(() => {
    if (!state || state.zoomAsked === zoomAsked.current) return
    zoomAsked.current = state.zoomAsked
    if (canvas.current) zoomKeepingCorner(canvas.current, state.zoom)
    if (!selectionZoom.current || !state.activeRect || !doc) return
    selectionZoom.current = false
    const [x0, y0] = state.activeRect
    const { left, top } = doc.pinned
    const view = canvas.current?.view()
    if (view) canvas.current?.panTo(x0 >= left ? Math.max(0, x0 - left) : view.x, y0 >= top ? Math.max(0, y0 - top) : view.y)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- when the zoom is asked for
  }, [state?.zoomAsked, state?.zoom])

  // The person's zoom (plan 0A): the status bar, View › Zoom, Cmd+= and the wheel
  // with Ctrl or Cmd zoom the view only (no undo step, no change of the
  // workbook), within 10%–400%.
  const zoomTo = (value: number) => {
    if (canvas.current) zoomKeepingCorner(canvas.current, value)
  }
  const zoomStep = (direction: 1 | -1) => {
    const view = canvas.current?.view()
    if (view) zoomTo(stepZoom(view.zoom, direction))
  }
  const zoomActions: ZoomActions = {
    zoom,
    zoomTo,
    toSelection: () => {
      const view = canvas.current?.view()
      if (!view || !doc) return
      selectionZoom.current = true
      void editor.run('view.zoomToSelection', { viewWidth: Math.max(1, view.width - doc.pinned.left * view.zoom), viewHeight: Math.max(1, view.height - doc.pinned.top * view.zoom) })
    },
  }
  const gridRegion = useRef<HTMLDivElement>(null)
  const pinned = useRef<RasterPins | null>(null)
  pinned.current = doc?.pinned ?? null
  const pins = useCallback(() => pinned.current, [])
  useSheetWheel(gridRegion, canvas, pins)
  // A drag past the grid's edge scrolls the view (edgeScroll.ts), whichever gesture the engine's
  // tool runs; it reads the tool's cursor and the state as they are at each frame.
  const edge = useRef({ cursor: tools.canvasTool.cursor, drawing: false, cell: [69, 19] as [number, number] })
  edge.current = { cursor: tools.canvasTool.cursor, drawing: state?.drawTool != null, cell: state?.defaultSize ?? [69, 19] }
  const viewerTool = useMemo<KitTool>(() => ({
    id: 'select', cursor: 'default',
    begin(start) {
      return { end(end) {
        void editor.run('select.gridPoints', { x: start.x, y: start.y, endX: end.x, endY: end.y })
      } }
    },
  }), [editor.run])
  const gridTool = useMemo(() => edgeScrolling(host.readOnly ? viewerTool : tools.canvasTool, () => {
    const view = canvas.current?.view()
    return { ...edge.current, pins: pinned.current, size: view ? { width: view.width, height: view.height } : null }
  }), [host.readOnly, viewerTool, tools.canvasTool])

  // View › Show › Formula Bar is the person's (an application setting): the engine
  // has it for agents (`view.formulaBar`), and the editor keeps it for the next time, giving it
  // to each workbook it opens before the bar shows.
  const storedBar = () => readKitStore<boolean>('sheet', 'formulaBar', (raw) => (typeof raw === 'boolean' ? raw : undefined))
  const barSynced = useRef<unknown>(null)
  useEffect(() => {
    if (!doc || !state) return
    if (barSynced.current !== doc) {
      const wanted = storedBar()
      if (wanted !== undefined && wanted !== state.formulaBar) {
        void editor.run('view.formulaBar', { showFormulaBar: wanted })
        return
      }
      barSynced.current = doc
      return
    }
    writeKitStore('sheet', 'formulaBar', state.formulaBar)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- per workbook and per change
  }, [doc, state?.formulaBar])
  const formulaBar = state ? (barSynced.current === doc ? state.formulaBar : (storedBar() ?? state.formulaBar)) : false
  // The box shows what the person last asked for until the engine answers; the bar follows the
  // engine.
  const [formulaBarBox, clickFormulaBar] = usePendingToggle('view.formulaBar', formulaBar, (on) => {
    writeKitStore('sheet', 'formulaBar', on)
    return editor.run('view.formulaBar', { showFormulaBar: on })
  })
  const showFormulaBar = () => void clickFormulaBar()

  // View › 高亮行列 is the person's too (on or off, and its colour): kept for the next time, and
  // given to each workbook opened before it shows.
  type Focus = { on: boolean; color: string }
  const storedFocus = () =>
    readKitStore<Focus>('sheet', 'focusCell', (raw) => {
      const value = raw as Partial<Focus> | null
      return value && typeof value.on === 'boolean' && typeof value.color === 'string' ? { on: value.on, color: value.color } : undefined
    })
  const focusSynced = useRef<unknown>(null)
  useEffect(() => {
    if (!doc || !state) return
    if (focusSynced.current !== doc) {
      focusSynced.current = doc
      const wanted = storedFocus()
      if (wanted && (wanted.on !== state.focusCell || wanted.color.toUpperCase() !== state.focusColor.toUpperCase())) void editor.run('view.focusCell', { focusCell: wanted.on, color: wanted.color })
      return
    }
    writeKitStore('sheet', 'focusCell', { on: state.focusCell, color: state.focusColor })
    // eslint-disable-next-line react-hooks/exhaustive-deps -- per workbook and per change
  }, [doc, state?.focusCell, state?.focusColor])

  // When the person's active cell moves (an arrow, Enter, Tab, Ctrl+arrow, the Name Box, Go To;
  // an agent's selection is its own and moves neither, KHP C3b) the view scrolls just enough to
  // show it, past the frozen rows and columns; a click on a cell in view leaves the view where it is (one partly in view is brought in
  // whole). Showing another sheet keeps the place that sheet was left at.
  const followed = useRef<{ sheet: string; active: string; received: number } | null>(null)
  const reveal = (rect: [number, number, number, number], from?: { x: number; y: number }) => {
    const view = views.get()
    if (!view || !doc) return
    const [x0, y0, x1, y1] = rect
    const { left, top } = doc.pinned ?? { left: 0, top: 0 }
    const width = view.width / view.zoom
    const height = view.height / view.zoom
    let { x, y } = from ?? view
    if (x0 >= left) {
      if (x0 - x < left) x = x0 - left
      else if (x1 - x > width) x = Math.min(x0 - left, x1 - width)
    }
    if (y0 >= top) {
      if (y0 - y < top) y = y0 - top
      else if (y1 - y > height) y = Math.min(y0 - top, y1 - height)
    }
    if (x !== view.x || y !== view.y) canvas.current?.panTo(Math.max(0, x), Math.max(0, y))
  }
  // Page Down and Page Up move the view as far as the active cell moved, so it stays where it was
  // on the screen; the key's request, if the engine answers it within a moment.
  const paging = useRef<{ before: [number, number, number, number]; view: { x: number; y: number }; at: number } | null>(null)
  useEffect(() => {
    if (!state?.activeRect || !doc) return
    const before = followed.current
    followed.current = { sheet: state.sheet, active: state.active, received: state.received }
    const paged = paging.current
    paging.current = null
    if (!before || before.received !== state.received || before.sheet !== state.sheet || before.active === state.active) return
    if (paged && performance.now() - paged.at < 2000) {
      const [x0, y0] = state.activeRect
      canvas.current?.panTo(Math.max(0, paged.view.x + x0 - paged.before[0]), Math.max(0, paged.view.y + y0 - paged.before[1]))
      return
    }
    reveal(state.activeRect)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- when the active cell moves
  }, [state?.sheet, state?.active, state?.activeRect?.join(), state?.received])
  // A thread gone to: once the workbook shows its sheet and cell, the view shows the cell, from
  // where that sheet is scrolled (a sheet shown again returns to its place first, above).
  useEffect(() => {
    if (!wentTo || !state?.activeRect || state.sheet !== wentTo.sheet || state.active !== wentTo.cell) return
    setWentTo(null)
    // Where the sheet is scrolled: kept as the view moves, and where a sheet shown again returns.
    reveal(state.activeRect, sheetViews.current.get(state.sheet))
    // eslint-disable-next-line react-hooks/exhaustive-deps -- when the thread's cell is shown
  }, [wentTo, state?.sheet, state?.active, state?.activeRect?.join()])
  // Typing in (or F2 on) an active cell scrolled out of view brings it back first:
  // the first character shows where it goes.
  const typing = useRef(false)
  useEffect(() => {
    const was = typing.current
    typing.current = state?.editing === true
    if (!state?.editing || was || !state.activeRect) return
    if (state.editCell && state.editCell.sheet !== state.sheet) return
    reveal(state.activeRect)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- when typing starts
  }, [state?.editing])
  /** Page Down / Up (Alt: across): a screenful of whole rows or columns at the sheet's size. */
  const page = (direction: 1 | -1, across: boolean, extend: boolean) => {
    const view = canvas.current?.view()
    if (!state || !doc || !view) return
    const { left, top } = doc.pinned
    const [width, height] = state.defaultSize
    const count = across ? Math.floor((view.width / view.zoom - left) / width) : Math.floor((view.height / view.zoom - top) / height)
    const by = direction * Math.max(1, count)
    if (extend) {
      canvas.current?.panTo(Math.max(0, across ? view.x + by * width : view.x), Math.max(0, across ? view.y : view.y + by * height))
    } else if (state.activeRect) {
      paging.current = { before: state.activeRect, view: { x: view.x, y: view.y }, at: performance.now() }
    }
    void editor.run('select.move', across ? { dr: 0, dc: by, extend } : { dr: by, dc: 0, extend })
  }

  // Names the engine makes up follow the editor's language: a table column with an empty header
  // is 列1 in Chinese, Column1 in English.
  useEffect(() => {
    if (doc) void editor.run('editor.wording', { columnPrefix: t('tableColumnPrefix') })
    // eslint-disable-next-line react-hooks/exhaustive-deps -- per workbook
  }, [doc])

  // The host's color scheme: the engine draws the grid in it (dark cells, gridlines and headings,
  // automatic text light; the workbook's own colours kept), at open and whenever the host changes
  // it, without a reload. A view setting: never saved, never a change of the workbook.
  const scheme = useColorScheme()
  useEffect(() => {
    if (doc) void editor.run('editor.scheme', { scheme }).catch(() => undefined)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- per workbook and scheme
  }, [doc, scheme])

  // A dialog a command asked for (a menu item run without the values it needs) opens here, once
  // per request: Format Cells, Insert Function and Unhide Sheet are the kit's own dialogs; any
  // other (Sort, Define Name, Data Validation, Hyperlink, New Formatting Rule, Picture) is the
  // command's parameters dialog. Opening and saving files are the host's.
  const dialogSeen = useRef(0)
  // The notice that comes with a validation message is not shown again as a toast.
  const validationShown = useRef({ seq: 0, text: '' })
  useEffect(() => {
    const asked = state?.dialog
    if (!asked) return
    if (asked.seq <= dialogSeen.current) {
      // Another workbook's engine counts from the start again.
      if (asked.seq < dialogSeen.current) dialogSeen.current = asked.seq
      return
    }
    dialogSeen.current = asked.seq
    switch (asked.name) {
      case 'formatCells':
        openFormatCells()
        break
      // Sort with no keys (Custom Sort): the range and the header guess are the engine's.
      case 'sort':
        openSortDialog({ range: String(asked.params.range ?? state?.selection ?? ''), header: asked.params.header !== false, active: state?.active ?? '' })
        break
      case 'insertFunction':
        openInsertFunction({
          onChoose: async (name) => {
            await editor.run('formula.insertFunction', { name })
            backToGrid()
          },
          onCancel: backToGrid,
        })
        break
      case 'unhideSheet':
        openUnhideSheets()
        break
      // A dragged block dropped onto cells that hold something (asked first).
      case 'moveCells': {
        const params = asked.params
        askConfirm({ title: t('moveTitle'), message: t('moveReplace'), testId: 'sheet-move-confirm', onOk: () => void editor.run('edit.moveCells', params).then(backToGrid) })
        break
      }
      // A filter button pressed: its list under it.
      case 'filterMenu':
        openFilterMenu(asked.params as unknown as FilterAsk)
        break
      // Alt+↓ (Option+↓) on a cell with a list: its entries.
      case 'validationList':
        openValidationList(true)
        break
      // A value its cell's validation refused: the message, with its answers.
      case 'validationError':
        validationShown.current = { seq: (state?.notice?.seq ?? 0), text: String(asked.params.message ?? '') }
        askValidation(asked.params as unknown as ValidationAsk)
        break
      case 'dataValidation':
        openValidationDialog()
        break
      // A formula that made a new circular reference (a warning once; the cells show 0).
      case 'circularReference':
        tell(t('circularTitle'), t('circularMessage'), 'sheet-circular')
        break
      case 'open':
      case 'saveAs':
      case 'saveChanges':
        break
      default:
        editor.ask(asked.command, asked.params)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per request
  }, [state?.dialog?.seq])

  // The commands the editor has its own windows for never show their parameters dialog: whatever
  // asks for one (a menu item, a ribbon tab's command list, the engine's request above) opens the
  // window instead, before the dialog paints.
  // Custom Sort asks the engine for its range first (its `sort` dialog above); Paste Special opens
  // its own dialog.
  const askedFor = editor.dialog?.command.id
  useLayoutEffect(() => {
    if (!askedFor) return
    if (askedFor === 'edit.goTo' || askedFor === 'edit.findOptions') {
      editor.setDialog(null)
      void editor.run(askedFor)
    } else if (askedFor === 'data.sort') {
      editor.setDialog(null)
      void editor.run('data.sort', {})
    } else if (askedFor === 'edit.pasteSpecial') {
      editor.setDialog(null)
      pasteSpecial()
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- per dialog asked for
  }, [editor.dialog])

  // What the engine tells the person (a checkbox typed in: 「复选框不可直接编辑，请删除后再插入」),
  // once each; the same words again within a moment (every key typed on it) show once.
  const noticeSeen = useRef({ seq: 0, text: '', at: 0 })
  useEffect(() => {
    const notice = state?.notice
    if (!notice) return
    const seen = noticeSeen.current
    if (notice.seq <= seen.seq) {
      if (notice.seq < seen.seq) seen.seq = notice.seq
      return
    }
    const now = Date.now()
    const asked = validationShown.current
    const inDialog = notice.text === asked.text && notice.seq <= asked.seq + 1
    const lost = lossNotice(notice.text, (line) => localizeError(phrase, t, line))
    if (lost) toast.warning(lost.title, { description: lost.description, duration: LOSS_NOTICE_MS })
    else if (!inDialog && !(notice.text === seen.text && now - seen.at < 800)) toast('info', localizeError(phrase, t, notice.text))
    noticeSeen.current = { seq: notice.seq, text: notice.text, at: now }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per notice
  }, [state?.notice?.seq])

  // A right-click on the grid: the engine selects what was pressed (unless it is selected) and
  // says whether it was a cell, a row or column heading, or the corner; its menu opens there.
  const gridMenu = async (event: MouseEvent<HTMLDivElement>) => {
    const surface = event.target instanceof HTMLCanvasElement ? event.target.closest('.kui-canvas')?.querySelector('canvas') : null
    const view = views.get()
    if (!surface || !view || !doc) return
    event.preventDefault()
    const box = surface.getBoundingClientRect()
    const sx = (event.clientX - box.left) / view.zoom
    const sy = (event.clientY - box.top) / view.zoom
    const pins = doc.pinned
    const at = { x: event.clientX, y: event.clientY }
    const answer = await editor.run('editor.contextMenu', { x: sx < pins.left ? sx : view.x + sx, y: sy < pins.top ? sy : view.y + sy })
    const target = answer ? (JSON.parse(answer) as { target?: string | null }).target : null
    if (target === 'cell' || target === 'rows' || target === 'cols' || target === 'all') showGridMenu({ at, target })
  }

  // The editor's own keys are a table (keys.ts): Page Down and Up, Cmd+Shift+Z, Cmd+0, Find, the
  // clipboard and the rest, each through the editor's ordered runs.
  const keyContext: KeyContext | null = state
    ? {
        state,
        readOnly: host.readOnly === true,
        run: (command, params = {}) => void editor.run(command, params),
        runWhenEnabled: (command) => void editor.runWhenEnabled(command),
        shortcuts: () => editor.commands,
        askCells: askInsertCells,
        answer: async (command, params = {}) => {
          const raw = await editor.run(command, params)
          return raw ? (JSON.parse(raw) as Record<string, unknown>) : null
        },
        openGoTo,
        openPasteSpecial: pasteSpecial,
        clipboard: (action) => void clipboard(action),
        copyText: (cut) => void copyText(cut),
        page,
        zoomStep,
        openFormatCells,
        openValidationList: () => openValidationList(true),
      }
    : null
  const keyDown = (event: KeyboardEvent<HTMLDivElement>) => pressKey(event, keyContext)
  const saveKey = (event: KeyboardEvent<HTMLDivElement>) => {
    if (!(event.metaKey || event.ctrlKey) || event.altKey || event.key.toLowerCase() !== 's') return
    event.preventDefault()
    if (!host.readOnly) void editor.save()
  }
  // The keys taken before kit-editor sees them (keys.ts, `capture`): Shift+Space would type a
  // space into the cell, a Mac's Ctrl+Enter would fill the selection. Only from the grid.
  // A triple-click in the cell being typed selects its text (the engine's tool sees presses, not
  // how many there were).
  const runRef = useRef(editor.run)
  runRef.current = editor.run
  useEffect(() => {
    const clicked = (event: globalThis.MouseEvent) => {
      if (event.detail === 3 && event.button === 0 && event.target instanceof Element && event.target.closest('.kui-canvas')) void runRef.current('editor.editText', { action: 'selectAll' })
    }
    document.addEventListener('click', clicked, true)
    return () => document.removeEventListener('click', clicked, true)
  }, [])
  const capturedKeys = useRef(keyContext)
  capturedKeys.current = keyContext
  useEffect(() => {
    const listen = (event: globalThis.KeyboardEvent) => {
      if (event.defaultPrevented || !(event.target instanceof Element) || !event.target.closest('.kui-text-sink, .kui-canvas')) return
      if (!pressKey(event, capturedKeys.current, true)) return
      event.preventDefault()
      event.stopImmediatePropagation()
    }
    document.addEventListener('keydown', listen, true)
    return () => document.removeEventListener('keydown', listen, true)
  }, [])

  const ribbons: Record<string, ReactNode> = {
    home: state ? <HomeTab info={state} onClipboard={(action) => void clipboard(action)} onPasteSpecial={pasteSpecial} pasteSpecialOff={pasteSpecialOff} /> : <CommandTab menu="Home" />,
    view: state ? <ViewTab info={state} formulaBar={formulaBarBox} onFormulaBar={showFormulaBar} zoom={zoomActions} /> : <CommandTab menu="View" />,
    formulas: (
      <>
        {/* Insert Function opens the kit's dialog; the function chosen starts the formula in the cell. */}
        <RibbonGroup label={phrase('Insert Function')} icon={FunctionSquare}>
          <RibbonButton
            icon={FunctionSquare}
            label={phrase('Insert Function')}
            size="large"
            primary
            disabled={!editor.enabled('formula.insertFunction')}
            onClick={() =>
              openInsertFunction({
                onChoose: async (name) => {
                  await editor.run('formula.insertFunction', { name })
                  backToGrid()
                },
                onCancel: backToGrid,
              })
            }
            data-testid="sheet-insert-function-button"
          />
        </RibbonGroup>
        <CommandTab menu="Formulas" exclude={['formula.insertFunction']} />
      </>
    ),
    insert: (
      <>
        {/* The engine's Illustrations (Pictures, Icons) join the kit's own; its Shapes is the kit's. */}
        <DrawingInsertGroup testId="sheet-drawing" merge="Insert/Illustrations" exclude={['shape.insert']} />
        <RibbonGroup label={t('chartInsert')} icon={ChartColumn}>
          <ChartInsertMenu testId="sheet-chart" />
        </RibbonGroup>
        {/* Charts and Text Box are the shared controls'; Symbol is the kit's panel. */}
        <CommandTab menu="Insert" exclude={['chart.insert', 'textBox.insert', 'symbol.insert']} omit={['Illustrations']} />
        <SymbolGroup />
        {/* New Comment on the selection (CM-C7), as in Review: the comments panel's new thread. */}
        <RibbonGroup label={t('commonComments')} icon={MessageSquarePlus}>
          <RibbonButton icon={MessageSquarePlus} label={t('commonNewComment')} size="large" disabled={!editor.enabled('comment.add')} onClick={() => void editor.run('comment.add')} data-testid="sheet-insert-comment" />
        </RibbonGroup>
      </>
    ),
    data: (
      <>
        <CommandTab menu="Data" exclude={['data.validation']} />
        {/* Data Validation is the kit's dialog (设置, 输入信息, 出错警告). */}
        <RibbonGroup label={phrase('Data Validation')} icon={ShieldCheckIcon}>
          <RibbonButton icon={ShieldCheckIcon} label={phrase('Data Validation')} size="large" primary disabled={!editor.enabled('data.validation')} onClick={openValidationDialog} data-testid="sheet-data-validation-button" />
        </RibbonGroup>
      </>
    ),
    draw: (
      <>
        <InkGroup testId="sheet-ink" />
        <CommandTab menu="Draw" exclude={['ink.select', 'ink.pen', 'ink.pencil', 'ink.highlighter', 'ink.eraser', 'ink.state']} />
      </>
    ),
  }
  // The pivot table the active cell is in: its fields in a panel beside the grid, until the person closes that. Where it
  // would leave the grid no room (a phone), it waits for the Field List button.
  const [fieldList, setFieldList] = useState(() => window.innerWidth >= 720)
  const { pivot, act } = usePivot(editor, host.readOnly === true ? null : (state?.pivotInfo?.id ?? null))
  const tabs: FrameTab[] = [
    // File: Save a Copy…, Export…, Print…, the workbook in its other format, Properties…
    // (the host keeps New, Open, Save, Save As and Close). A document opened to view (a preview)
    // keeps File (exporting), Review and View.
    {
      ...fileTab(editor, {
        // Save as Kition Sheet, with an Excel workbook open.
        own: copyRows(host.init.document.path).map((row) => ({ label: t(row.label), command: row.command })),
        onKitCommand: (command) => {
          const extension = COPY_ROWS.get(command)
          if (extension && doc) {
            writeCopy((name) => doc.invoke<Uint8Array>('bytesAs', name), host, extension, assets.current ?? undefined)
              .then((written) => {
                toast('success', t('copyWritten', { name: written.slice(written.lastIndexOf('/') + 1) }))
                // The person goes on in the new file, in this tab.
                void host.peer.request('host/open', { link: { path: `/${written}` }, placement: 'tab' }).catch(() => undefined)
              })
              .catch((error: unknown) => toast('error', t('copyFailed'), localizeError(phrase, t, error)))
          }
        },
      }),
      view: true,
    },
    ...TABS.map(([id, menu]) => ({ id, label: phrase(menu), view: id === 'file' || id === 'review' || id === 'view', ribbon: ribbons[id] ?? <CommandTab menu={menu} /> })),
    ...(state?.table ? [{ id: 'tableDesign', label: t('tableTools'), ribbon: <TableDesignTab info={state} /> }] : []),
    ...(state?.pivotInfo
      ? [
          { id: 'pivotAnalyze', label: t('pivotTable'), ribbon: <PivotAnalyzeTab info={state.pivotInfo} pivot={pivot} fieldList={fieldList} onFieldList={setFieldList} /> },
          { id: 'pivotDesign', label: t('pivotDesign'), ribbon: <PivotDesignTab info={state.pivotInfo} pivot={pivot} /> },
        ]
      : []),
    ...(state?.shape ? [{ id: 'shapeFormat', label: t('drawingShapeFormat'), ribbon: <DrawingFormatGroup ids={state.shapes.length ? state.shapes : [state.shape]} testId="sheet-drawing" /> }] : []),
    ...(state?.chart
      ? [
          {
            id: 'chartDesign',
            label: phrase('Chart Design'),
            ribbon: (
              <>
                {/* A chart shows the sheet's cells: its data are edited there (Select Data). */}
                <ChartDesignGroups id={state.chart} testId="sheet-chart" dataEditable={false} formats={['axes', 'labelPosition', 'lineWidth', 'marker', 'smooth', 'trends', 'combo']} />
                {/* Chart Elements is the shared controls' (title, axis titles, legend, labels, gridlines). */}
                <CommandTab menu="Chart Design" exclude={['chart.set', 'chart.changeType', 'chart.addElement']} />
              </>
            ),
          },
        ]
      : []),
  ]
  const activeTab = tabs.some((item) => item.id === tab) ? tab : 'home'

  // File › Export… (KitCommon CM-F): the whole workbook (PDF), the active sheet, the selection
  // (PDF, a picture), or sheets typed as a range (PDF); a one-sheet file of a workbook of several
  // is named after its sheet too.
  const sheetIndex = state ? Math.max(0, state.sheets.indexOf(state.sheet)) : 0
  const sheetCount = state?.sheets.length ?? 1
  // The parameters an agent has for it, named for a person; `sheet` is an id, and the scopes choose the sheets.
  const exportFields = useMemo<ExportOptions['fields']>(() => ({ sheet: null, fitToPage: { label: t('exportFitToPage') }, bom: { label: t('exportBom') }, scale: { label: t('exportScale') } }), [t])
  const exportOptions: ExportOptions = {
    fields: exportFields,
    scopes: [
      { id: 'workbook', label: t('exportWorkbook'), formats: ['pdf'], params: () => ({ pages: `1-${sheetCount}` }) },
      { id: 'sheet', label: t('exportSheet'), formats: ['pdf', 'csv', 'html', 'png'], params: () => ({ pages: String(sheetIndex + 1) }) },
      { id: 'selection', label: t('exportSelection'), formats: ['pdf', 'png'], params: () => ({ pages: String(sheetIndex + 1), cells: state?.selection ?? 'A1' }) },
      { id: 'sheets', label: t('exportSheets'), formats: ['pdf'], range: true },
    ],
    defaultScope: 'workbook',
    baseName: (value) => {
      const stem = (host.init.document.name || host.init.document.path.slice(host.init.document.path.lastIndexOf('/') + 1)).replace(/\.[^.]+$/, '') || 'Book'
      const one = ['csv', 'html', 'png'].includes(String(value.format)) && sheetCount > 1 && state
      return one ? `${stem} - ${state.sheet.replace(/[\\/:*?"<>|]/g, '_')}` : stem
    },
  }
  // Comments (KitCommon CM-C): the workbook's own threads on every host (Q3). A thread is on a cell
  // (its corner, CommentMarks.tsx); a new one goes on the selection, named by the engine's anchor.
  // Who edits and deletes which comment is the one rule of the shared comment commands (CM-C12),
  // the panel's default: Sheet gives no canEdit or canDelete of its own.
  // A .csv or .tsv has no place for comments (owner 2026-12-18): the engine refuses the comment
  // commands, so New Comment's buttons and menu rows are off, and New Comment from the comments
  // panel or a shortcut says why instead of opening the field.
  const plainText = plainTextFormat(host.init.document.name || host.init.document.path)
  const commentOptions: CommentsOptions = {
    revisionKey: state?.commentsKey,
    // A press on a marker shows the thread beside its cells (CommentMarks.tsx); with the panel open
    // the thread is also the one selected there.
    markers: 'kit',
    selectionAnchor: plainText ? () => ({ refused: t('commentsUnsupported', { format: plainText }) }) : comments.anchor,
    markerVariant: () => 'cell',
    // The panel's search, its filters (the person's own threads and those that mention them) and
    // its order: the workbook's (sheet by sheet, cell by cell), or the newest comment first.
    searchable: true,
    filters: ['open', 'resolved', 'all', 'mine'],
    sort: 'position',
  }
  const findOptions = useSheetFind(editor)

  return (
    <KitEditorProvider editor={editor} tools={steadyTools}>
      <EditorFrame
        tabs={tabs}
        tab={activeTab}
        onTab={setTab}
        canvas={frameCanvas}
        panels={state?.pivotInfo && fieldList && host.readOnly !== true ? <PivotPanel pivot={pivot} act={act} onClose={() => setFieldList(false)} /> : null}
        autosave
        zoom={zoom}
        zoomControl={{ fit: false, presets: ZOOM_PRESETS, min: MIN_ZOOM, max: MAX_ZOOM, step: 'tens', testIds: { out: 'sheet-zoom-out', in: 'sheet-zoom-in' }, commands: 'frame' }}
        exportOptions={exportOptions}
        commentOptions={commentOptions}
        findOptions={findOptions}
        commandDialog={{
          label: (key, command) => {
            if (command.id === 'theme.set' || command.id === 'theme.colors') return t('themePreset')
            if (command.id === 'theme.fonts') return t(key === 'major' ? 'themeHeadingFont' : 'themeBodyFont')
          },
          choice: (key, value, command) =>
            key === 'name' && (command.id === 'theme.set' || command.id === 'theme.colors') ? t(value === '' ? 'themeChoosePreset' : `theme:${value}`) : undefined,
        }}
        propertiesOptions={{ factLabels: (key) => (key === 'cells' ? t('sheetFactCells') : key === 'formulas' ? t('sheetFactFormulas') : key === 'lastModifiedBy' ? t('sheetFactLastModifiedBy') : undefined) }}
        ownKeys={OWN_KEYS}
        onKeyDown={keyDown}
        statusEnd={state ? <FocusCellButton info={state} place="status" /> : null}
        status={
          state ? (
            <>
              <span data-testid="sheet-status">{t('sheetSelection', { sheet: state.sheet, selection: state.selection })}</span>
              <SelectionFigures stats={state.stats} format={state.style.numberFormat} t={t} />
            </>
          ) : null
        }
      >
        {state && formulaBar ? (
            <FormulaBar info={state} />
        ) : null}
        <div className="kui-row" onContextMenu={(event) => void gridMenu(event)}>
          <div className="sheet-grid-workspace" data-testid="sheet-grid-workspace">
          <div className="sheet-grid-viewport" id={gridId} ref={gridRegion}>
          {kept.ready ? <KitDocumentCanvas canvas={canvas} viewMemory={viewMemory} framed={false} tool={gridTool} decorate={gridDecoration} onView={(view) => {
            views.set(view)
            camera.current = { x: view.x, y: view.y, zoom: view.zoom }
            kept.moved()
            setZoom(view.zoom)
            if (shown.current) sheetViews.current.set(shown.current.sheet, { x: view.x, y: view.y })
            if (!doc) return
            if (reach.current.doc !== doc) reach.current = { doc, right: 0, bottom: 0 }
            const right = Math.max(0, view.x) + view.width / view.zoom
            const bottom = Math.max(0, view.y) + view.height / view.zoom
            if (right > reach.current.right || bottom > reach.current.bottom) {
              reach.current = { doc, right: Math.max(right + 512, reach.current.right), bottom: Math.max(bottom + 600, reach.current.bottom) }
              void editor.run('editor.viewport', { right: reach.current.right, bottom: reach.current.bottom })
            }
            // Where the view is scrolled to, once it rests: a freeze starts at the cell shown at its
            // top-left.
            window.clearTimeout(scrolled.current.timer)
            const at = { x: Math.max(0, view.x), y: Math.max(0, view.y) }
            scrolled.current.timer = window.setTimeout(() => {
              if (at.x === scrolled.current.x && at.y === scrolled.current.y) return
              scrolled.current = { ...scrolled.current, ...at }
              // Back from far away (Cmd+↓ to the last row and up again), the sheet's reach comes
              // back to what the view needs, so the scrollbar's thumb is not left at its smallest
              // a little past the view, as when it grows.
              const shrink = (now: number, need: number) => (now > need * 4 + 10_000 ? need : now)
              reach.current = { doc, right: shrink(reach.current.right, right + 512), bottom: shrink(reach.current.bottom, bottom + 600) }
              void editor.run('editor.viewport', { right: reach.current.right, bottom: reach.current.bottom, ...at })
            }, 120)
          }}>
            {state?.formulaHint && doc ? (
              <CellFormulaHints hint={state.formulaHint} views={views} pins={doc.pinned} onPick={(name) => void editor.run('editor.acceptFunction', { name })} />
            ) : null}
            {state && doc ? <ValidationOverlay info={state} views={views} pins={doc.pinned} /> : null}
            {state && doc ? <FormulaErrorNote info={state} views={views} pins={doc.pinned} /> : null}
            {doc ? <FilterMenu views={views} pins={doc.pinned} /> : null}
            {doc && host.init.capabilities.some(c => ['presence', 'lease', 'history-authors'].includes(c)) ? <SheetCollaboration doc={doc} views={views} revision={change.revision} /> : null}
            {doc ? (
              <CommentMarkers run={comments.run} change={session.info?.revision ?? change.revision} sheet={state?.sheet} views={views} pins={doc.pinned} label={(count) => t('commentThread', { count })} notesShown={state?.notesShown === true} repliesLabel={(count) => t('commentReplies', { count })} />
            ) : null}
          </KitDocumentCanvas> : null}
          </div>
          {doc && !session.failure ? <SheetScrollbars views={views} canvas={canvas} width={doc.width} height={doc.height} controls={gridId} vertical={t('verticalScroll')} horizontal={t('horizontalScroll')} /> : null}
          </div>
        </div>
        {state ? (
            <SheetTabs info={state} />
        ) : null}
        {state ? <GridMenu info={state} onClipboard={(action) => void clipboard(action)} onPasteSpecial={pasteSpecial} pasteSpecialOff={pasteSpecialOff} /> : null}
        {state ? <GoToDialog /> : null}
      </EditorFrame>
      {/* Beside the frame, not in it: a key pressed on a window's button (Delete, an arrow) would go on to the frame, and to the grid. Save saves from a window too. */}
      <div style={{ display: 'contents' }} onKeyDown={saveKey}>
        {state ? <SheetDialogs info={state} /> : null}
        <InsertFunctionDialog />
        <AskDialog />
        <AnswerDialog />
        {state ? <SortDialog /> : null}
        {state ? <PasteSpecialDialog /> : null}
        <ValidationAlert />
        {state ? <ValidationDialog info={state} /> : null}
        <SymbolDialog />
        {state ? <FormatCellsDialog info={state} /> : null}
        {state ? <TableStyleDialogs info={state} /> : null}
        {state ? <PivotFilterDialog /> : null}
      </div>
    </KitEditorProvider>
  )
}

/** A figure as the status bar shows it: up to 15 significant digits, without float noise. */
/** The plain-text format of the file `name` (`CSV`, `TSV`), which holds no comments; `null` for any other (the engine's `io::plain_text`). */
function plainTextFormat(name: string): 'CSV' | 'TSV' | null {
  const extension = /\.([^./\\]+)$/.exec(name)?.[1]?.toLowerCase()
  return extension === 'csv' ? 'CSV' : extension === 'tsv' || extension === 'tab' || extension === 'txt' ? 'TSV' : null
}

/** The sheet and cell of the thread a `comment.goto` (`next`, `previous`) answer names (`{id: "thread:…", cell: "Sheet1!B3"}`). */
function threadCell(answer: string | null): { sheet: string; cell: string } | null {
  let cell: unknown
  try {
    cell = answer ? (JSON.parse(answer) as { cell?: unknown }).cell : null
  } catch {
    return null
  }
  if (typeof cell !== 'string') return null
  const at = cell.lastIndexOf('!')
  if (at <= 0) return null
  const name = cell.slice(0, at)
  const sheet = /^'.*'$/.test(name) ? name.slice(1, -1).replace(/''/g, "'") : name
  return { sheet, cell: cell.slice(at + 1) }
}

function figure(value: number) {
  return String(Number(value.toPrecision(15)))
}

/**
 * The average as the status bar shows it: with the decimals of the active cell's
 * number format, at most two; in General, rounded to two and without trailing zeros.
 */
function averageFigure(value: number, format: string | undefined) {
  const decimals = format && format !== 'General' && /0/.test(format) ? Math.min(2, /\.(0+)/.exec(format)?.[1].length ?? 0) : null
  if (decimals != null) return value.toFixed(decimals)
  return figure(Math.round(value * 100) / 100)
}

/**
 * The status bar's sum, average and count of the selected cells, when more than one cell holds
 * something; the sum and average when some of them are numbers.
 */
function SelectionFigures({ stats, format, t }: { stats: SelectionStats | null; format?: string; t: (key: string, params?: Record<string, string | number>) => string }) {
  if (!stats || stats.count < 2) return null
  return (
    <span className="sheet-figures" data-testid="sheet-stats">
      {stats.numeric > 0 ? <span data-testid="sheet-stat-sum">{t('statSum', { value: figure(stats.sum) })}</span> : null}
      {stats.numeric > 0 && stats.average != null ? <span data-testid="sheet-stat-average">{t('statAverage', { value: averageFigure(stats.average, format) })}</span> : null}
      <span data-testid="sheet-stat-count">{t('statCount', { value: stats.count })}</span>
    </span>
  )
}
