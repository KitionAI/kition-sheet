import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { Button, Checkbox, Modal, ModalBody, ModalContent, ModalFooter, ModalHeader, ModalTitle, Select, TextInput, useKitEditor } from '@kition/base/editor'
import { Textarea } from '@kition/tessera/ui'
import { backFromWindow } from './sheet'

/**
 * What a ribbon button or a menu row asks before it does its work (New Note's text, Goal Seek's cells, a column's
 * width): a small window of named fields, each with the value there is or the selection in it. What OK cannot do is said
 * in the window (or in a notice), which stays with what was typed.
 */
export type AskField = {
  key: string
  label: string
  value?: string
  /**
   * `cells` (the default) a reference or a word; `number`; `text` several lines; `choice` one of `choices`; `check` a
   * box, whose value is `true` or empty.
   */
  kind?: 'cells' | 'number' | 'text' | 'choice' | 'check'
  choices?: Array<{ value: string; label: string }>
  /** What the field takes, shown in it while it is empty. */
  hint?: string
  /** It may stay empty. */
  optional?: boolean
  /** Spaces at its ends are part of it. */
  exact?: boolean
  /** Asked only with these values in the other fields (a date's unit, for a series of dates); left out of them else. */
  when?: (values: Record<string, string>) => boolean
}
export type Ask = {
  title: string
  testId: string
  /** What the values are for, above the fields. */
  about?: string
  fields: AskField[]
  /** The field the keyboard starts in; the first without a value, else the first. */
  start?: string
  /**
   * Does it: true when it is done, false when a notice says why not, or why not in the window's own line. `changed` are
   * the fields whose value is no longer the one the window opened with.
   */
  onOk: (values: Record<string, string>, changed: Set<string>) => Promise<boolean | string> | boolean | string
  /** One more thing that can be done (Remove Link), which closes the window. */
  also?: { id: string; label: string; run: () => void | Promise<unknown> }
}

let current: Ask | null = null
const listeners = new Set<(ask: Ask | null) => void>()
const show = (ask: Ask | null) => {
  current = ask
  for (const listener of listeners) listener(ask)
}
export const openAsk = (ask: Ask) => show(ask)
/** What a field holds as its window opens. */
const first = (field: AskField) => field.value ?? (field.kind === 'choice' ? (field.choices?.[0]?.value ?? '') : '')

export function AskDialog() {
  const { t } = useKitEditor()
  const [ask, setAsk] = useState<Ask | null>(current)
  const [values, setValues] = useState<Record<string, string>>({})
  const [why, setWhy] = useState('')
  const busy = useRef(false)
  const shown = useRef(false)
  const body = useRef<HTMLDivElement>(null)
  useEffect(() => {
    listeners.add(setAsk)
    return () => {
      listeners.delete(setAsk)
    }
  }, [])
  /** The keyboard goes to the field the window starts with, its text selected. */
  const begin = (asked: Ask) => {
    const fields = [...(body.current?.querySelectorAll<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>('[data-field]') ?? [])]
    const typed = fields.filter((field) => !(field instanceof HTMLSelectElement))
    const first = fields.find((field) => field.dataset.field === asked.start) ?? typed.find((field) => !asked.start && !field.value) ?? typed[0] ?? fields[0]
    if (first && !(first instanceof HTMLSelectElement)) first.select()
    first?.focus()
  }
  useEffect(() => {
    const replaces = shown.current
    shown.current = ask != null
    if (!ask) return
    setValues(Object.fromEntries(ask.fields.map((field) => [field.key, first(field)])))
    setWhy('')
    // One that takes the place of another (a scenario's values, after its name) is not opened anew.
    if (!replaces) return
    const frame = window.requestAnimationFrame(() => begin(ask))
    return () => window.cancelAnimationFrame(frame)
  }, [ask])
  if (!ask) return null
  const close = () => show(null)
  const valueOf = (field: AskField) => values[field.key] ?? field.value ?? ''
  const set = (key: string, value: string) => {
    setWhy('')
    setValues((was) => ({ ...was, [key]: value }))
  }
  const now = Object.fromEntries(ask.fields.map((field) => [field.key, valueOf(field)]))
  const fields = ask.fields.filter((field) => !field.when || field.when(now))
  const ok = async () => {
    if (busy.current) return
    const plain = (field: AskField, value: string) => (field.exact || field.kind === 'text' ? value : value.trim())
    const given = Object.fromEntries(fields.map((field) => [field.key, plain(field, valueOf(field))]))
    const changed = new Set(fields.filter((field) => given[field.key] !== plain(field, first(field))).map(({ key }) => key))
    const empty = fields.find((field) => !field.optional && field.kind !== 'check' && !given[field.key].trim())
    if (empty) {
      setWhy(t('askMissing', { field: empty.label }))
      body.current?.querySelector<HTMLElement>(`[data-field="${empty.key}"]`)?.focus()
      return
    }
    busy.current = true
    try {
      const done = await ask.onOk(given, changed)
      if (typeof done === 'string') setWhy(done)
      // What OK did may have opened a window of its own (Goal Seek's result): only this one closes.
      else if (done && current === ask) close()
    } finally {
      busy.current = false
    }
  }
  const keyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== 'Enter' || event.nativeEvent.isComposing || event.keyCode === 229 || event.target instanceof HTMLButtonElement) return
    // In a text of several lines Enter starts a line; Cmd+Enter (Ctrl+Enter) is OK.
    if (event.target instanceof HTMLTextAreaElement && !event.metaKey && !event.ctrlKey) return
    event.preventDefault()
    void ok()
  }
  return (
    <Modal open onOpenChange={(open) => (open ? undefined : close())}>
      <ModalContent
        size="sm"
        dismissible={false}
        aria-describedby={undefined}
        onOpenAutoFocus={(event) => {
          event.preventDefault()
          window.requestAnimationFrame(() => begin(ask))
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          backFromWindow()
        }}
        onKeyDown={keyDown}
        data-testid={ask.testId}
      >
        <ModalHeader>
          <ModalTitle>{ask.title}</ModalTitle>
        </ModalHeader>
        <ModalBody>
          <div className="sheet-dialog-form sheet-ask" ref={body}>
            {ask.about ? <p className="sheet-ask-about">{ask.about}</p> : null}
            {fields.map((field) =>
              field.kind === 'check' ? (
                <Checkbox key={field.key} label={field.label} checked={valueOf(field) === 'true'} onChange={(checked) => set(field.key, checked ? 'true' : '')} testId={`${ask.testId}-${field.key}`} />
              ) : (
              <label className={field.kind === 'text' ? 'sheet-dialog-row sheet-ask-text' : 'sheet-dialog-row'} key={field.key}>
                <span>{field.label}</span>
                {field.kind === 'choice' ? (
                  <Select value={valueOf(field)} onChange={(event) => set(field.key, event.target.value)} data-field={field.key} data-testid={`${ask.testId}-${field.key}`}>
                    {(field.choices ?? []).map((choice) => (
                      <option key={choice.value} value={choice.value}>
                        {choice.label}
                      </option>
                    ))}
                  </Select>
                ) : field.kind === 'text' ? (
                  <Textarea value={valueOf(field)} placeholder={field.hint} onChange={(event) => set(field.key, event.target.value)} data-field={field.key} data-testid={`${ask.testId}-${field.key}`} />
                ) : (
                  <TextInput type="text" inputMode={field.kind === 'number' ? 'decimal' : undefined} value={valueOf(field)} placeholder={field.hint} spellCheck={false} onChange={(event) => set(field.key, event.target.value)} data-field={field.key} data-testid={`${ask.testId}-${field.key}`} />
                )}
              </label>
              ),
            )}
            <p className="sheet-ask-why" role="alert" data-testid={`${ask.testId}-why`}>
              {why}
            </p>
          </div>
        </ModalBody>
        <ModalFooter className="sheet-dialog-actions">
          <Button variant="primary" onClick={() => void ok()} data-testid={`${ask.testId}-ok`}>
            {t('ok')}
          </Button>
          {ask.also ? (
            <Button
              variant="secondary"
              onClick={() => {
                close()
                void ask.also?.run()
              }}
              data-testid={`${ask.testId}-${ask.also.id}`}
            >
              {ask.also.label}
            </Button>
          ) : null}
          <Button variant="secondary" onClick={close} data-testid={`${ask.testId}-cancel`}>
            {t('cancel')}
          </Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  )
}
