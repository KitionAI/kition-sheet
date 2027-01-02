import { useEffect, useMemo, useState } from 'react'
import { Button, Modal, ModalBody, ModalContent, ModalFooter, ModalHeader, ModalTitle, Select, TextInput, useKitEditor } from '@kition/base/editor'
import { ListBox } from '@kition/tessera/ui'
import { backToGrid } from './sheet'
import { functionText } from './strings'

/** A function as `formula.functions` lists it. */
type Listed = { name: string; category: string; signature: string; description: string }

/** What the dialog does with the function chosen, and when it is closed without one. */
type Request = {
  onChoose: (name: string) => void | Promise<void>
  onCancel: () => void
  /** The category it opens at; the functions used most when unset. */
  category?: string
  /** The functions used last, newest first, listed as a category of their own (`recent`). */
  recent?: string[]
}

let current: Request | null = null
const listeners = new Set<(request: Request | null) => void>()
const show = (request: Request | null) => {
  current = request
  for (const listener of listeners) listener(request)
}

/** Opens Insert Function (fx). */
export const openInsertFunction = (request: Request = { onChoose: () => undefined, onCancel: backToGrid }) => show(request)

/** The functions offered first, as 常用函数 (Most Used). */
const COMMON = ['SUM', 'AVERAGE', 'IF', 'COUNT', 'MAX', 'MIN', 'VLOOKUP', 'SUMIF', 'COUNTIF', 'ROUND', 'IFERROR', 'TODAY']
const CATEGORIES = ['financial', 'dateTime', 'mathTrig', 'statistical', 'lookup', 'database', 'text', 'logical', 'information', 'engineering', 'compatibility', 'web', 'cube']

/**
 * Insert Function: search for a function or choose a category, choose a function
 * (its syntax and what it does show under the list) and OK puts it in the formula at the caret.
 */
export function InsertFunctionDialog() {
  const { query, t } = useKitEditor()
  const [request, setRequest] = useState<Request | null>(current)
  const [all, setAll] = useState<Listed[]>([])
  const [search, setSearch] = useState('')
  const [category, setCategory] = useState('common')
  const [chosen, setChosen] = useState<string | null>(null)
  useEffect(() => {
    listeners.add(setRequest)
    return () => {
      listeners.delete(setRequest)
    }
  }, [])
  useEffect(() => {
    if (!request) return
    setSearch('')
    setCategory(request.category ?? 'common')
    if (!all.length) void query<Listed[]>('formula.functions', {}).then((found) => setAll(Array.isArray(found) ? found : []))
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per opening
  }, [request])
  const shown = useMemo(() => {
    const needle = search.trim().toLowerCase()
    if (needle) {
      // The function of that name, the names that begin with it, the others with it, then the descriptions.
      const rank = (f: Listed) => {
        const name = f.name.toLowerCase()
        return name === needle ? 0 : name.startsWith(needle) ? 1 : name.includes(needle) ? 2 : functionText(t, f.name, f.description).toLowerCase().includes(needle) ? 3 : 4
      }
      return all.filter((f) => rank(f) < 4).sort((one, other) => rank(one) - rank(other))
    }
    if (category === 'common' || category === 'recent') return (category === 'common' ? COMMON : (request?.recent ?? [])).map((name) => all.find((f) => f.name === name)).filter((f): f is Listed => f != null)
    if (category === 'all') return all
    return all.filter((f) => f.category === category)
  }, [all, category, request, search, t])
  // The first function is chosen when the list changes.
  useEffect(() => {
    setChosen((was) => (was && shown.some((f) => f.name === was) ? was : (shown[0]?.name ?? null)))
  }, [shown])
  const picked = shown.find((f) => f.name === chosen) ?? null

  if (!request) return null
  const close = () => {
    show(null)
    request.onCancel()
  }
  const choose = (name: string | null) => {
    if (!name) return
    show(null)
    void request.onChoose(name)
  }
  const move = (by: number) => {
    if (!shown.length) return
    const at = Math.max(0, Math.min(shown.length - 1, shown.findIndex((f) => f.name === chosen) + by))
    setChosen(shown[at]?.name ?? null)
    document.querySelector(`[data-testid="sheet-insert-function-list"] [data-index="${at}"]`)?.scrollIntoView({ block: 'nearest' })
  }

  return (
    <Modal open onOpenChange={(open) => (open ? undefined : close())}>
      <ModalContent size="md" dismissible={false} aria-describedby={undefined} onCloseAutoFocus={(event) => event.preventDefault()} data-testid="sheet-insert-function">
        <ModalHeader>
          <ModalTitle>{t('insertFunction')}</ModalTitle>
        </ModalHeader>
        <ModalBody>
          <div className="sheet-function-dialog">
            <label className="sheet-function-row">
              <span>{t('functionSearch')}</span>
              <TextInput
                value={search}
                autoFocus
                spellCheck={false}
                onChange={(event) => setSearch(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
                    event.preventDefault()
                    move(event.key === 'ArrowDown' ? 1 : -1)
                  } else if (event.key === 'Enter') {
                    event.preventDefault()
                    choose(chosen)
                  }
                }}
                data-testid="sheet-insert-function-search"
              />
            </label>
            <label className="sheet-function-row">
              <span>{t('functionCategory')}</span>
              <Select value={category} disabled={search.trim() !== ''} onChange={(event) => setCategory(event.target.value)} data-testid="sheet-insert-function-category">
                {[...(request.recent ? ['recent'] : []), 'common', 'all', ...CATEGORIES].map((id) => (
                  <option key={id} value={id}>
                    {t(`fnCategory:${id}`)}
                  </option>
                ))}
              </Select>
            </label>
            <span>{t('functionPick')}</span>
            {/* A double-click or Enter on a function inserts it. */}
            <ListBox
              className="sheet-function-list"
              label={t('functionPick')}
              rows={shown.map((f, index) => ({ key: f.name, label: f.name, data: { name: f.name, index } }))}
              selected={chosen ? [chosen] : []}
              onSelect={([name]) => name && setChosen(name)}
              onActivate={(name) => choose(name)}
              empty={all.length ? t(category === 'recent' && !search.trim() ? 'functionNoneRecent' : 'functionNone') : undefined}
              testId="sheet-insert-function-list"
            />
            <div className="sheet-function-about" data-testid="sheet-insert-function-about">
              {picked ? (
                <>
                  <b>{picked.signature}</b>
                  <div>{functionText(t, picked.name, picked.description)}</div>
                </>
              ) : null}
            </div>
          </div>
        </ModalBody>
        <ModalFooter className="sheet-dialog-actions">
          <Button variant="primary" disabled={!picked} onClick={() => choose(chosen)} data-testid="sheet-insert-function-ok">
            {t('ok')}
          </Button>
          <Button variant="secondary" onClick={close} data-testid="sheet-insert-function-cancel">
            {t('cancel')}
          </Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  )
}
