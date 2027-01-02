import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { Button, Modal, ModalBody, ModalContent, ModalFooter, ModalHeader, ModalTitle, Select, TextInput, useKitEditor } from '@kition/base/editor'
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
  /** `cells` (the default) a reference or a word; `number`; `text` several lines; `choice` one of `choices`. */
  kind?: 'cells' | 'number' | 'text' | 'choice'
  choices?: Array<{ value: string; label: string }>
  /** What the field takes, shown in it while it is empty. */
  hint?: string
  /** It may stay empty. */
  optional?: boolean
}
export type Ask = {
  title: string
  testId: string
  /** What the values are for, above the fields. */
  about?: string
  fields: AskField[]
  /** Does it: true when it is done, false when a notice says why not, or why not in the window's own line. */
  onOk: (values: Record<string, string>) => Promise<boolean | string>
}

let current: Ask | null = null
const listeners = new Set<(ask: Ask | null) => void>()
const show = (ask: Ask | null) => {
  current = ask
  for (const listener of listeners) listener(ask)
}
export const openAsk = (ask: Ask) => show(ask)

export function AskDialog() {
  const { t } = useKitEditor()
  const [ask, setAsk] = useState<Ask | null>(current)
  const [values, setValues] = useState<Record<string, string>>({})
  const [why, setWhy] = useState('')
  const busy = useRef(false)
  const body = useRef<HTMLDivElement>(null)
  useEffect(() => {
    listeners.add(setAsk)
    return () => {
      listeners.delete(setAsk)
    }
  }, [])
  useEffect(() => {
    if (!ask) return
    setValues(Object.fromEntries(ask.fields.map((field) => [field.key, field.value ?? (field.kind === 'choice' ? (field.choices?.[0]?.value ?? '') : '')])))
    setWhy('')
  }, [ask])
  if (!ask) return null
  const close = () => show(null)
  const valueOf = (field: AskField) => values[field.key] ?? field.value ?? ''
  const set = (key: string, value: string) => {
    setWhy('')
    setValues((was) => ({ ...was, [key]: value }))
  }
  const ok = async () => {
    if (busy.current) return
    const given = Object.fromEntries(ask.fields.map((field) => [field.key, field.kind === 'text' ? valueOf(field) : valueOf(field).trim()]))
    const empty = ask.fields.find((field) => !field.optional && !given[field.key].trim())
    if (empty) {
      setWhy(t('askMissing', { field: empty.label }))
      body.current?.querySelector<HTMLElement>(`[data-field="${empty.key}"]`)?.focus()
      return
    }
    busy.current = true
    try {
      const done = await ask.onOk(given)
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
          window.requestAnimationFrame(() => {
            // The first field without a value, else the first, its value chosen.
            const fields = [...(body.current?.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>('input[data-field], textarea[data-field]') ?? [])]
            const first = fields.find((field) => !field.value) ?? fields[0]
            first?.select()
            ;(first ?? body.current?.querySelector<HTMLElement>('[data-field]'))?.focus()
          })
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
            {ask.fields.map((field) => (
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
            ))}
            <p className="sheet-ask-why" role="alert" data-testid={`${ask.testId}-why`}>
              {why}
            </p>
          </div>
        </ModalBody>
        <ModalFooter className="sheet-dialog-actions">
          <Button variant="primary" onClick={() => void ok()} data-testid={`${ask.testId}-ok`}>
            {t('ok')}
          </Button>
          <Button variant="secondary" onClick={close} data-testid={`${ask.testId}-cancel`}>
            {t('cancel')}
          </Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  )
}
