import { useEffect, useId, useRef, useState, useSyncExternalStore } from 'react'
import { Button, Checkbox, Modal, ModalBody, ModalContent, ModalFooter, ModalHeader, ModalTitle, Select, TextInput, Textarea, useKitEditor, useReadOnly } from '@kition/base/editor'
import { ChevronDownIcon as ChevronDown } from '@kition/tessera/icons/react'
import { Tabs, tabIdOf } from '@kition/tessera/ui'
import { toScreen, type Pins } from './commentAnchors'
import type { ViewStore } from './CommentMarks'
import { within } from './ribbon/answers'
import { backToGrid, type SheetInfo, type ValidationRule } from './sheet'
import { localizeError } from './strings'

/** What the editor asks about a value its cell's validation refused (`dialog` `validationError`). */
export type ValidationAsk = { style: 'stop' | 'warning' | 'information'; title: string; message: string; cell: string }

type Store<T> = { value: T; listeners: Set<(value: T) => void> }
const store = <T,>(value: T): Store<T> => ({ value, listeners: new Set() })
const set = <T,>(s: Store<T>, value: T) => {
  s.value = value
  for (const listener of s.listeners) listener(value)
}
const useStore = <T,>(s: Store<T>) => {
  const [value, setValue] = useState(s.value)
  useEffect(() => {
    s.listeners.add(setValue)
    return () => {
      s.listeners.delete(setValue)
    }
  }, [s])
  return value
}

const alert = store<ValidationAsk | null>(null)
const list = store<boolean>(false)
const dialog = store<boolean>(false)

/** Shows the message for a value its cell's validation refused. */
export const askValidation = (ask: ValidationAsk) => set(alert, ask)
/** Opens (or closes) the active cell's list of entries (its dropdown arrow, Alt+↓). */
export const openValidationList = (open = true) => set(list, open)
/** Opens Data › Data Validation for the selection. */
export const openValidationDialog = () => set(dialog, true)

/**
 * The active cell's data validation on the grid: a list's arrow at the right of
 * the cell (its entries drop down under the cell; one chosen goes in), and the rule's input
 * message beside the cell while it is selected.
 */
export function ValidationOverlay({ info, views, pins }: { info: SheetInfo; views: ViewStore; pins: Pins }) {
  const { run, t } = useKitEditor()
  // A viewer gets no list of entries to type into the cell (the input message still shows).
  const readOnly = useReadOnly()
  const view = useSyncExternalStore(views.subscribe, views.get)
  const open = useStore(list)
  const panel = useRef<HTMLDivElement>(null)
  const validation = info.validation
  // Another cell, or typing, closes the list.
  useEffect(() => {
    if (open && (!validation?.list || info.editing)) openValidationList(false)
  }, [info.active, info.editing, info.sheet])
  useEffect(() => {
    if (!open) return
    const away = (event: PointerEvent) => {
      if (panel.current && event.target instanceof Node && !panel.current.contains(event.target)) openValidationList(false)
    }
    const key = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation()
        openValidationList(false)
        backToGrid()
      }
    }
    window.addEventListener('pointerdown', away, true)
    window.addEventListener('keydown', key, true)
    return () => {
      window.removeEventListener('pointerdown', away, true)
      window.removeEventListener('keydown', key, true)
    }
  }, [open])
  if (!validation || !view || info.editing || info.shape) return null
  const [x0, y0, x1, y1] = validation.rect
  const topLeft = toScreen(view, pins, x0, y0)
  const bottomRight = toScreen(view, pins, x1, y1)
  if (bottomRight.x < 0 || bottomRight.y < 0 || topLeft.x > view.width || topLeft.y > view.height) return null
  const height = Math.max(12, bottomRight.y - topLeft.y)
  const choose = async (entry: string) => {
    openValidationList(false)
    await run('cell.set', { cell: validation.cell, input: entry })
    backToGrid()
  }
  return (
    <>
      {validation.list && !readOnly ? (
        <button
          type="button"
          className="sheet-validation-arrow"
          style={{ left: bottomRight.x + 1, top: topLeft.y, height }}
          aria-label={t('validationPick')}
          aria-expanded={open}
          onPointerDown={(event) => event.stopPropagation()}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => openValidationList(!open)}
          data-testid="sheet-validation-arrow"
        >
          <ChevronDown size={12} aria-hidden="true" />
        </button>
      ) : null}
      {open && validation.list && !readOnly ? (
        <div
          ref={panel}
          className="sheet-validation-list"
          role="listbox"
          style={{ left: topLeft.x, top: bottomRight.y + 1, minWidth: Math.max(60, bottomRight.x - topLeft.x + 18) }}
          onPointerDown={(event) => event.stopPropagation()}
          onMouseDown={(event) => event.preventDefault()}
          data-testid="sheet-validation-list"
        >
          {validation.list.map((entry, index) => (
            <button key={`${index}:${entry}`} type="button" role="option" aria-selected={info.content === entry} onClick={() => void choose(entry)} data-testid={`sheet-validation-option-${entry}`}>
              {entry}
            </button>
          ))}
        </div>
      ) : null}
      {validation.prompt && !open ? (
        <div className="sheet-validation-prompt" style={{ left: bottomRight.x + (validation.list && !readOnly ? 20 : 4), top: bottomRight.y + 4 }} role="tooltip" data-testid="sheet-validation-prompt">
          {validation.prompt.title ? <strong>{validation.prompt.title}</strong> : null}
          {validation.prompt.message ? <span>{validation.prompt.message}</span> : null}
        </div>
      ) : null}
    </>
  )
}

/**
 * The message for a value its cell's validation refused: a Stop rule's with 重试 and
 * 取消, a Warning's (「是否继续？」) with 是, 否 and 取消, an Information's with 确定 and 取消.
 */
export function ValidationAlert() {
  const { run, t, phrase } = useKitEditor()
  const ask = useStore(alert)
  if (!ask) return null
  const answer = (choice: 'retry' | 'accept' | 'cancel') => {
    set(alert, null)
    void run('editor.validation', { answer: choice }).then(() => backToGrid())
  }
  const message = phrase(ask.message)
  const title = ask.title || t(ask.style === 'stop' ? 'validationStopTitle' : ask.style === 'warning' ? 'validationWarningTitle' : 'validationInfoTitle')
  return (
    <Modal open onOpenChange={(open) => (open ? undefined : answer('cancel'))}>
      <ModalContent size="sm" dismissible={false} aria-describedby={undefined} onCloseAutoFocus={(event) => event.preventDefault()} data-testid="sheet-validation-alert" data-style={ask.style}>
        <ModalHeader>
          <ModalTitle>{title}</ModalTitle>
        </ModalHeader>
        <ModalBody>
          <p className={`sheet-validation-message sheet-validation-${ask.style}`} data-testid="sheet-validation-message">
            {message}
          </p>
          {ask.style === 'warning' ? <p>{t('validationContinue')}</p> : null}
        </ModalBody>
        <ModalFooter className="sheet-dialog-actions">
          {ask.style === 'stop' ? (
            <>
              <Button variant="primary" onClick={() => answer('retry')} data-testid="sheet-validation-retry">
                {t('validationRetry')}
              </Button>
              <Button variant="secondary" onClick={() => answer('cancel')} data-testid="sheet-validation-cancel">
                {t('cancel')}
              </Button>
            </>
          ) : ask.style === 'warning' ? (
            <>
              <Button variant="primary" onClick={() => answer('accept')} data-testid="sheet-validation-yes">
                {t('validationYes')}
              </Button>
              <Button variant="secondary" onClick={() => answer('retry')} data-testid="sheet-validation-no">
                {t('validationNo')}
              </Button>
              <Button variant="secondary" onClick={() => answer('cancel')} data-testid="sheet-validation-cancel">
                {t('cancel')}
              </Button>
            </>
          ) : (
            <>
              <Button variant="primary" onClick={() => answer('accept')} data-testid="sheet-validation-ok">
                {t('ok')}
              </Button>
              <Button variant="secondary" onClick={() => answer('cancel')} data-testid="sheet-validation-cancel">
                {t('cancel')}
              </Button>
            </>
          )}
        </ModalFooter>
      </ModalContent>
    </Modal>
  )
}

const KINDS = ['any', 'whole', 'decimal', 'list', 'date', 'time', 'textLength', 'custom'] as const
const OPERATORS = ['between', 'notBetween', 'equal', 'notEqual', 'greaterThan', 'lessThan', 'greaterThanOrEqual', 'lessThanOrEqual'] as const
const BLANK_RULE: ValidationRule = {
  range: '',
  kind: 'any',
  operator: 'between',
  value: '',
  secondValue: null,
  ignoreBlank: true,
  dropdown: true,
  showInput: true,
  inputTitle: '',
  inputMessage: '',
  showError: true,
  errorStyle: 'stop',
  errorTitle: '',
  errorMessage: '',
}

/**
 * Data › Data Validation: 设置 (allow, data, the values or the list's source,
 * ignore blanks, the in-cell arrow), 输入信息 (the message shown when the cell is selected) and
 * 出错警告 (the style, title and message for a value refused); 全部清除, 确定 and 取消. It edits the
 * active cell's rule, for the whole selection.
 */
export function ValidationDialog({ info }: { info: SheetInfo }) {
  const { run, t } = useKitEditor()
  const open = useStore(dialog)
  const [tab, setTab] = useState<'settings' | 'input' | 'error'>('settings')
  const [rule, setRule] = useState<ValidationRule>(BLANK_RULE)
  const opened = useRef(BLANK_RULE)
  const pages = useId()
  useEffect(() => {
    if (!open) return
    setTab('settings')
    // The selection gets the rule, so its formulas are those of the selection's first cell.
    opened.current = info.validation ? { ...BLANK_RULE, ...info.validation.rule, ...info.validation.selected } : BLANK_RULE
    setRule(opened.current)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per opening
  }, [open])
  if (!open) return null
  const close = () => {
    set(dialog, false)
    backToGrid()
  }
  const change = (part: Partial<ValidationRule>) => setRule({ ...rule, ...part })
  const two = rule.operator === 'between' || rule.operator === 'notBetween'
  const compares = rule.kind === 'whole' || rule.kind === 'decimal' || rule.kind === 'date' || rule.kind === 'time' || rule.kind === 'textLength'
  const ok = async () => {
    const range = info.selection
    close()
    // The rule as it was, for cells that all have it: there is no step to undo.
    if (info.validation && JSON.stringify(rule) === JSON.stringify(opened.current) && within(range, info.validation.rule.range)) return
    if (rule.kind === 'any' && !rule.inputTitle && !rule.inputMessage) {
      // One cell without a rule has none to lose, and there is no step to undo.
      if (!info.validation && range === info.active) return
      await run('data.validation', { range, clear: true })
      return
    }
    await run('data.validation', {
      range,
      kind: rule.kind,
      operator: rule.operator,
      value: rule.value,
      ...(compares && two && rule.secondValue ? { secondValue: rule.secondValue } : {}),
      ignoreBlank: rule.ignoreBlank,
      dropdown: rule.dropdown,
      showInput: rule.showInput,
      inputTitle: rule.inputTitle,
      inputMessage: rule.inputMessage,
      showError: rule.showError,
      errorStyle: rule.errorStyle,
      errorTitle: rule.errorTitle,
      errorMessage: rule.errorMessage,
    })
  }
  const field = (label: string, value: string, onChange: (value: string) => void, testId: string) => (
    <label className="sheet-validation-field">
      <span>{label}</span>
      <TextInput value={value} onChange={(event) => onChange(event.target.value)} data-testid={testId} />
    </label>
  )
  return (
    <Modal open onOpenChange={(next) => (next ? undefined : close())}>
      <ModalContent size="md" dismissible={false} aria-describedby={undefined} onCloseAutoFocus={(event) => event.preventDefault()} data-testid="sheet-validation-dialog">
        <ModalHeader>
          <ModalTitle>{t('validationTitle')}</ModalTitle>
        </ModalHeader>
        <ModalBody>
          <Tabs
            className="sheet-fc-tabs"
            items={(['settings', 'input', 'error'] as const).map((id) => ({ key: id, label: t(id === 'settings' ? 'validationSettings' : id === 'input' ? 'validationInputTab' : 'validationErrorTab'), testId: `sheet-validation-tab-${id}` }))}
            activeKey={tab}
            onChange={(key) => setTab(key as typeof tab)}
            panelId={pages}
          />
          {tab === 'settings' ? (
            <div className="sheet-validation-pane" role="tabpanel" id={pages} aria-labelledby={tabIdOf(pages, tab)}>
              <p className="sheet-validation-heading">{t('validationCriteria')}</p>
              <label className="sheet-validation-field">
                <span>{t('validationAllow')}</span>
                <Select value={rule.kind} onChange={(event) => change({ kind: event.target.value as ValidationRule['kind'], value: '', secondValue: null })} data-testid="sheet-validation-type">
                  {KINDS.map((kind) => (
                    <option key={kind} value={kind}>
                      {t(`validationKind-${kind}`)}
                    </option>
                  ))}
                </Select>
              </label>
              {compares ? (
                <>
                  <label className="sheet-validation-field">
                    <span>{t('validationData')}</span>
                    <Select value={rule.operator} onChange={(event) => change({ operator: event.target.value })} data-testid="sheet-validation-operator">
                      {OPERATORS.map((op) => (
                        <option key={op} value={op}>
                          {t(`validationOp-${op}`)}
                        </option>
                      ))}
                    </Select>
                  </label>
                  {field(two ? t('validationMinimum') : t('validationValue'), rule.value, (value) => change({ value: value }), 'sheet-validation-formula1')}
                  {two ? field(t('validationMaximum'), rule.secondValue ?? '', (value) => change({ secondValue: value }), 'sheet-validation-formula2') : null}
                </>
              ) : null}
              {rule.kind === 'list' ? field(t('validationSource'), rule.value, (value) => change({ value: value }), 'sheet-validation-source') : null}
              {rule.kind === 'custom' ? field(t('validationFormula'), rule.value, (value) => change({ value: value }), 'sheet-validation-formula') : null}
              {rule.kind !== 'any' ? (
                <Checkbox label={t('validationIgnoreBlank')} checked={rule.ignoreBlank} onChange={(checked) => change({ ignoreBlank: checked })} testId="sheet-validation-ignore-blank" />
              ) : null}
              {rule.kind === 'list' ? (
                <Checkbox label={t('validationDropdown')} checked={rule.dropdown} onChange={(checked) => change({ dropdown: checked })} testId="sheet-validation-dropdown" />
              ) : null}
            </div>
          ) : tab === 'input' ? (
            <div className="sheet-validation-pane" role="tabpanel" id={pages} aria-labelledby={tabIdOf(pages, tab)}>
              <Checkbox label={t('validationShowInput')} checked={rule.showInput} onChange={(checked) => change({ showInput: checked })} testId="sheet-validation-show-input" />
              {field(t('validationTitleField'), rule.inputTitle, (value) => change({ inputTitle: value }), 'sheet-validation-input-title')}
              <label className="sheet-validation-field">
                <span>{t('validationInputMessage')}</span>
                <Textarea value={rule.inputMessage} onChange={(event) => change({ inputMessage: event.target.value })} rows={4} data-testid="sheet-validation-input-message" />
              </label>
            </div>
          ) : (
            <div className="sheet-validation-pane" role="tabpanel" id={pages} aria-labelledby={tabIdOf(pages, tab)}>
              <Checkbox label={t('validationShowError')} checked={rule.showError} onChange={(checked) => change({ showError: checked })} testId="sheet-validation-show-error" />
              <label className="sheet-validation-field">
                <span>{t('validationStyle')}</span>
                <Select value={rule.errorStyle} onChange={(event) => change({ errorStyle: event.target.value as ValidationRule['errorStyle'] })} data-testid="sheet-validation-style">
                  <option value="stop">{t('validationStyleStop')}</option>
                  <option value="warning">{t('validationStyleWarning')}</option>
                  <option value="information">{t('validationStyleInfo')}</option>
                </Select>
              </label>
              {field(t('validationTitleField'), rule.errorTitle, (value) => change({ errorTitle: value }), 'sheet-validation-error-title')}
              <label className="sheet-validation-field">
                <span>{t('validationErrorMessage')}</span>
                <Textarea value={rule.errorMessage} onChange={(event) => change({ errorMessage: event.target.value })} rows={4} data-testid="sheet-validation-error-message" />
              </label>
            </div>
          )}
        </ModalBody>
        <ModalFooter className="sheet-dialog-actions">
          <Button variant="secondary" onClick={() => setRule({ ...BLANK_RULE })} data-testid="sheet-validation-clear-all">
            {t('validationClearAll')}
          </Button>
          <span className="sheet-filter-spacer" />
          <Button variant="primary" onClick={() => void ok()} disabled={rule.kind !== 'any' && (!rule.value.trim() || (compares && two && !rule.secondValue?.trim()))} data-testid="sheet-validation-ok">
            {t('ok')}
          </Button>
          <Button variant="secondary" onClick={close} data-testid="sheet-validation-dialog-cancel">
            {t('cancel')}
          </Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  )
}

/**
 * Why the formula being typed was not entered, under the cell: the cell stays typed until the formula is put right or Escape.
 */
export function FormulaErrorNote({ info, views, pins }: { info: SheetInfo; views: ViewStore; pins: Pins }) {
  const { t, phrase } = useKitEditor()
  const view = useSyncExternalStore(views.subscribe, views.get)
  if (!info.formulaError || !info.editing || !info.activeRect || !view) return null
  const [x0, , , y1] = info.activeRect
  const at = toScreen(view, pins, x0, y1)
  return (
    <div className="sheet-validation-prompt sheet-formula-error" style={{ left: at.x, top: at.y + 4 }} role="alert" data-testid="sheet-formula-error">
      <span>{localizeError(phrase, t, info.formulaError)}</span>
    </div>
  )
}
