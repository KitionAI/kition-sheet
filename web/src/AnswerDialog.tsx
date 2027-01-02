import { useEffect, useRef, useState } from 'react'
import { Button, Modal, ModalBody, ModalContent, ModalFooter, ModalHeader, ModalTitle, useKitEditor } from '@kition/base/editor'
import { ListBox, type ListHandle } from '@kition/tessera/ui'
import { backFromWindow } from './sheet'

/**
 * What a ribbon button answers (the names, the cells a formula reads, the objects on the sheet): a small window with
 * the rows it found, or a sentence when it found none, and what can be done with the row chosen.
 */
export type AnswerRow = { key: string; label: string; detail?: string; /** At the row's end: a count. */ value?: string; /** The heading it is listed under. */ group?: string }
export type AnswerAction = { id: string; label: string; /** Without a row chosen too. */ always?: boolean; /** The window stays (the rows may change). */ stays?: boolean; /** Grey for this row (Move Up on the first). */ off?: (key: string) => boolean; run: (key: string) => void | Promise<unknown> }
export type Answer = {
  title: string
  testId: string
  /** What the rows are, above them. */
  about?: string
  rows: AnswerRow[]
  /** The row chosen at first; else the one chosen before, or the first. */
  chosen?: string
  groups?: Array<{ key: string; label: string }>
  /** What is said instead of the rows when there are none. */
  none: string
  /** The first one is the main button, which Enter and a double-click on a row press too. */
  actions?: AnswerAction[]
}

/** The heights (px) of a row of one line and of two, and of a heading: known, so that only those in view are drawn. */
const ROW = 24
const ROW_WITH_DETAIL = 40
const HEADING = 24
const MAX_HEIGHT = 320

let current: Answer | null = null
const listeners = new Set<(answer: Answer | null) => void>()
const show = (answer: Answer | null) => {
  current = answer
  for (const listener of listeners) listener(answer)
}
export const openAnswer = (answer: Answer) => show(answer)

export function AnswerDialog() {
  const { t } = useKitEditor()
  const [answer, setAnswer] = useState<Answer | null>(current)
  const [chosen, setChosen] = useState<string | null>(null)
  const list = useRef<ListHandle>(null)
  useEffect(() => {
    listeners.add(setAnswer)
    return () => {
      listeners.delete(setAnswer)
    }
  }, [])
  // The first row is chosen, and the row chosen stays so while it is listed.
  useEffect(() => {
    setChosen((was) => answer?.chosen ?? (answer?.rows.some((row) => row.key === was) ? was : (answer?.rows[0]?.key ?? null)))
  }, [answer])
  if (!answer) return null
  const { rows, actions = [], testId } = answer
  const close = () => show(null)
  const press = (action: AnswerAction | undefined, key = chosen) => {
    if (!action || (!action.always && !key) || (key && action.off?.(key))) return
    if (!action.stays) close()
    void action.run(key ?? '')
  }
  const main = rows.length || actions[0]?.always ? actions[0] : undefined
  const rowHeight = rows.some((row) => row.detail) ? ROW_WITH_DETAIL : ROW
  return (
    <Modal open onOpenChange={(open) => (open ? undefined : close())}>
      <ModalContent
        size="md"
        dismissible={false}
        aria-describedby={undefined}
        onOpenAutoFocus={(event) => {
          event.preventDefault()
          // The rows take the arrows and Enter; without any, the one button there is to press.
          window.requestAnimationFrame(() => {
            if (rows.length && actions.length) list.current?.focus()
            else document.querySelector<HTMLElement>(`[data-testid="${testId}-${main?.id ?? 'close'}"]`)?.focus()
          })
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          backFromWindow()
        }}
        data-testid={testId}
      >
        <ModalHeader>
          <ModalTitle>{answer.title}</ModalTitle>
        </ModalHeader>
        <ModalBody>
          <div className="sheet-dialog-form">
            {rows.length ? (
              <>
                {answer.about ? <p className="sheet-ask-about">{answer.about}</p> : null}
                <ListBox
                  className="sheet-answer-list"
                  style={{ height: Math.min(MAX_HEIGHT, rows.length * rowHeight + (answer.groups?.length ?? 0) * HEADING + 2) }}
                  virtual
                  rowHeight={rowHeight}
                  groupHeight={HEADING}
                  label={answer.title}
                  handle={list}
                  rows={rows.map((row) => ({
                    key: row.key,
                    label: row.label,
                    ...(row.detail ? { description: row.detail } : {}),
                    ...(row.value != null ? { trailing: <span className="sheet-answer-value">{row.value}</span> } : {}),
                    ...(row.group ? { group: row.group } : {}),
                    data: { key: row.key },
                  }))}
                  groups={answer.groups}
                  selection={actions.length ? 'single' : 'none'}
                  selected={actions.length && chosen ? [chosen] : []}
                  onSelect={([key]) => key && setChosen(key)}
                  onActivate={(key) => press(main, key)}
                  testId={`${testId}-list`}
                />
              </>
            ) : (
              <p data-testid={`${testId}-none`}>{answer.none}</p>
            )}
          </div>
        </ModalBody>
        <ModalFooter className="sheet-dialog-actions">
          {actions.map((action, index) =>
            rows.length || action.always ? (
              <Button key={action.id} variant={index === 0 ? 'primary' : 'secondary'} disabled={(!action.always && !chosen) || (chosen != null && action.off?.(chosen) === true)} onClick={() => press(action)} data-testid={`${testId}-${action.id}`}>
                {action.label}
              </Button>
            ) : null,
          )}
          <Button variant={main ? 'secondary' : 'primary'} onClick={close} data-testid={`${testId}-close`}>
            {t('findClose')}
          </Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  )
}
