import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { Button, Dialog, TextInput, useKitEditor } from '@kition/base/editor'
import { backToGrid, wentToField } from './sheet'

/**
 * Go To (Ctrl+G, F5, Home › Find & Select › Go To): a small window beside the grid that selects a
 * reference or a name (`edit.goTo`) and closes; an invalid one says so and the window stays. It
 * leaves the sheet usable while it is open; Escape closes it and gives the grid the keyboard back.
 * Find and Replace are the editor frame's find bar (Cmd+F, Ctrl+H); Go To is a place, not a search.
 */
type Request = { seq: number; from: Element | null } | null
let current: Request = null
let seq = 0
const listeners = new Set<(request: Request) => void>()
const show = (request: Request) => {
  current = request
  for (const listener of listeners) listener(request)
}
/** Opens Go To, its reference chosen. */
export const openGoTo = () => show({ seq: ++seq, from: document.activeElement })

/** The reference typed last (this session). */
let kept = ''
/** Where the window was dragged to (this session only). */
let place: { x: number; y: number } | null = null

/** The window's first place: the grid's top right corner, 12 px in. */
const firstPlace = () => {
  const grid = document.querySelector('.sheet-grid-viewport')?.getBoundingClientRect()
  const width = 380
  if (!grid) return { x: Math.max(0, window.innerWidth - width - 12), y: 96 }
  return { x: Math.max(0, Math.round(grid.right - width - 12)), y: Math.max(0, Math.round(grid.top + 12)) }
}

export function GoToDialog() {
  const { session, t } = useKitEditor()
  const [request, setRequest] = useState<Request>(current)
  const [reference, setReference] = useState(kept)
  const [status, setStatus] = useState('')
  const [at, setAt] = useState(place)
  const field = useRef<HTMLInputElement>(null)
  const busy = useRef(false)
  useEffect(() => {
    listeners.add(setRequest)
    return () => {
      listeners.delete(setRequest)
    }
  }, [])
  // Each request: the reference chosen (after the menu that asked has closed and handed the
  // keyboard back to where it was), unless the person went to another field meanwhile.
  useEffect(() => {
    if (!request) return
    setStatus('')
    if (!at) setAt(firstPlace())
    const focus = () => {
      if (document.activeElement !== field.current && wentToField(request.from)) return
      field.current?.focus()
      field.current?.select()
    }
    window.requestAnimationFrame(focus)
    window.setTimeout(() => {
      if (document.activeElement !== field.current) focus()
    }, 80)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per request
  }, [request?.seq])
  if (!request) return null
  const close = () => {
    show(null)
    setStatus('')
    backToGrid()
  }
  const go = async () => {
    const text = reference.trim()
    if (!text || busy.current) return
    busy.current = true
    try {
      await session.run('edit.goTo', { reference: text })
      close()
    } catch {
      setStatus(t('goToInvalid'))
    } finally {
      busy.current = false
    }
  }
  // Ctrl+G in the window chooses the reference again; Enter goes (an input method's Enter is its own).
  const keyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.nativeEvent.isComposing || event.keyCode === 229) return
    if (event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey && event.code === 'KeyG') {
      event.preventDefault()
      event.stopPropagation()
      field.current?.focus()
      field.current?.select()
      return
    }
    if (event.key !== 'Enter' || event.metaKey || event.ctrlKey || event.altKey) return
    event.preventDefault()
    void go()
  }
  return (
    <div className="sheet-find-host" onKeyDown={keyDown}>
      <Dialog
        modal={false}
        title={t('goToTitle')}
        testId="sheet-goto"
        position={at}
        onMove={(moved) => {
          place = moved
          setAt(moved)
        }}
        onClose={close}
        onEscape={(event) => {
          event.preventDefault()
          close()
        }}
        actions={
          <>
            <Button variant="secondary" onClick={close} data-testid="sheet-goto-close">
              {t('findClose')}
            </Button>
            <Button variant="primary" disabled={!reference.trim()} onClick={() => void go()} data-testid="sheet-goto-ok">
              {t('goToOk')}
            </Button>
          </>
        }
      >
        <div className="sheet-dialog-form">
          <label className="sheet-dialog-row">
            <span>{t('goToReference')}</span>
            <TextInput
              ref={field}
              className="sheet-find-field"
              type="text"
              value={reference}
              placeholder={t('goToHint')}
              spellCheck={false}
              onChange={(event) => {
                kept = event.target.value
                setReference(event.target.value)
                setStatus('')
              }}
              data-testid="sheet-goto-reference"
            />
          </label>
          <p className="sheet-find-status" aria-live="polite" data-testid="sheet-goto-status">
            {status}
          </p>
        </div>
      </Dialog>
    </div>
  )
}
