import { useEffect, useRef, useState } from 'react'
import { Button, Checkbox, Modal, ModalBody, ModalContent, ModalFooter, ModalHeader, ModalTitle, TextInput, useKitEditor } from '@kition/base/editor'
import { askedItems, itemsLike, shownItems, toggled } from './pivotFields'
import { runPivot } from './pivotRun'
import { backFromWindow } from './sheet'

/** The most items drawn at once: the others are found by searching. */
const DRAWN = 500

type Ask = { pivot: number; field: string }
let current: Ask | null = null
const listeners = new Set<(ask: Ask | null) => void>()
const show = (ask: Ask | null) => {
  current = ask
  for (const listener of listeners) listener(ask)
}
/** Asks which items of a field its pivot table shows. */
export const openPivotFilter = (ask: Ask) => show(ask)

/** Filter: a field's items, each with a tick, a search for them, and one tick for all that the search finds. */
export function PivotFilterDialog() {
  const editor = useKitEditor()
  const { t } = editor
  const [ask, setAsk] = useState<Ask | null>(current)
  const [held, setHeld] = useState<{ items: string[]; selected: string[] | null } | null>(null)
  const [ticks, setTicks] = useState<ReadonlySet<string>>(new Set())
  const [search, setSearch] = useState('')
  const field = useRef<HTMLInputElement>(null)
  const busy = useRef(false)
  useEffect(() => {
    listeners.add(setAsk)
    return () => {
      listeners.delete(setAsk)
    }
  }, [])
  useEffect(() => {
    setHeld(null)
    setSearch('')
    if (!ask) return undefined
    let stale = false
    void editor.run('editor.pivotItems', ask).then((text) => {
      if (stale) return
      // A table or a field that is gone: a notice says so.
      if (text == null) return show(null)
      const answer = JSON.parse(text) as { items: string[]; selected: string[] | null }
      setHeld(answer)
      setTicks(shownItems(answer.items, answer.selected))
    })
    return () => {
      stale = true
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- per field asked for
  }, [ask])
  if (!ask) return null
  const close = () => show(null)
  const items = held?.items
  const found = itemsLike(items ?? [], search)
  const on = found.filter((item) => ticks.has(item)).length
  const ok = async () => {
    if (busy.current || !held || !ticks.size) return
    const was = shownItems(held.items, held.selected)
    if (held.items.every((item) => ticks.has(item) === was.has(item))) return close()
    busy.current = true
    try {
      if (await runPivot(editor, { command: 'pivot.filter', params: { ...ask, selected: askedItems(held.items, ticks) } })) close()
    } finally {
      busy.current = false
    }
  }
  return (
    <Modal open onOpenChange={(open) => (open ? undefined : close())}>
      <ModalContent
        size="sm"
        dismissible={false}
        aria-describedby={undefined}
        onOpenAutoFocus={(event) => {
          event.preventDefault()
          field.current?.focus()
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          backFromWindow()
        }}
        onKeyDown={(event) => {
          if (event.key !== 'Enter' || event.nativeEvent.isComposing || event.keyCode === 229 || event.target instanceof HTMLButtonElement) return
          event.preventDefault()
          void ok()
        }}
        data-testid="sheet-pivot-filter"
      >
        <ModalHeader>
          <ModalTitle>{t('pivotFilterTitle', { field: ask.field })}</ModalTitle>
        </ModalHeader>
        <ModalBody>
          <div className="sheet-pivot-filter">
            <TextInput ref={field} value={search} onChange={(event) => setSearch(event.target.value)} placeholder={t('filterSearch')} aria-label={t('filterSearch')} data-testid="sheet-pivot-filter-search" />
            <div className="sheet-filter-list" role="group" aria-label={ask.field}>
              {found.length ? (
                <Checkbox
                  label={t(search.trim() ? 'filterAllResults' : 'filterAll')}
                  checked={on === found.length}
                  indeterminate={on > 0 && on < found.length}
                  onChange={() => setTicks(toggled(ticks, found, on < found.length))}
                  testId="sheet-pivot-filter-all"
                />
              ) : null}
              {found.slice(0, DRAWN).map((item) => (
                <Checkbox key={item} label={item} checked={ticks.has(item)} onChange={(ticked) => setTicks(toggled(ticks, [item], ticked))} testId={`sheet-pivot-filter-item-${item}`} />
              ))}
              {found.length > DRAWN ? <div className="sheet-filter-none">{t('pivotFilterMore', { count: found.length - DRAWN })}</div> : null}
              {items && !found.length ? <div className="sheet-filter-none">{t('filterNoMatch')}</div> : null}
            </div>
            <p className="sheet-pivot-filter-note" role="status">{items && !ticks.size ? t('pivotFilterOne') : ''}</p>
          </div>
        </ModalBody>
        <ModalFooter className="sheet-dialog-actions">
          <Button variant="primary" disabled={!items || !ticks.size} onClick={() => void ok()} data-testid="sheet-pivot-filter-ok">{t('ok')}</Button>
          <Button variant="secondary" onClick={close} data-testid="sheet-pivot-filter-cancel">{t('cancel')}</Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  )
}
