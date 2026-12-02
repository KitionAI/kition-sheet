import { useEffect, useState } from 'react'
import { Button, Checkbox, Dialog, Select, useFrameFind, useKitEditor } from '@kition/sdk/editor'
import { ListBox } from '@kition/tessera/ui'
import { backToGrid } from './sheet'

/**
 * Find Options (Home › Find & Select › Find Options…): where the editor frame's find bar looks
 * and how it matches, beyond its Match Case and Whole Word: within the sheet or the whole
 * workbook, by rows or by columns, in formulas or in values, and whole cells only
 * (`edit.findOptions`, which Find and Replace use until they are changed again). Find All lists
 * every cell that matches the bar's text with these options; choosing one selects it.
 */
type Options = { within: 'sheet' | 'workbook'; byColumns: boolean; lookIn: 'formulas' | 'values'; wholeCell: boolean }
type Hit = { sheet: string | null; cell: string; value: string }

let opener: (() => void) | null = null
/** Opens Find Options with the options Find uses now. */
export const openFindOptions = () => opener?.()

export function FindOptionsDialog() {
  const { query, run, t } = useKitEditor()
  const find = useFrameFind()
  const [open, setOpen] = useState(false)
  const [options, setOptions] = useState<Options>({ within: 'sheet', byColumns: false, lookIn: 'formulas', wholeCell: false })
  const [hits, setHits] = useState<Hit[] | null>(null)
  const [status, setStatus] = useState('')
  useEffect(() => {
    opener = () => {
      setHits(null)
      setStatus('')
      setOpen(true)
      void query<Options>('edit.findOptions', {}).then((now) => {
        if (now) setOptions(now)
      })
    }
    return () => {
      opener = null
    }
  }, [query])
  if (!open) return null
  const set = (change: Partial<Options>) => {
    setOptions((was) => ({ ...was, ...change }))
    setHits(null)
    setStatus('')
  }
  const close = () => {
    setOpen(false)
    backToGrid()
  }
  const text = find?.query ?? ''
  const findAll = async () => {
    if (!text) return
    try {
      const answer = await query<{ count: number; results: Hit[] }>('edit.find', { text, all: true, ...options })
      setHits(answer?.results ?? [])
      setStatus(answer ? t('findCount', { count: answer.count }) : t('findNone', { what: text }))
    } catch {
      setHits([])
      setStatus(t('findNone', { what: text }))
    }
  }
  const apply = () => {
    void run('edit.findOptions', options).then(close)
  }
  return (
    <Dialog
      title={t('findOptionsTitle')}
      testId="sheet-find-options"
      onClose={close}
      actions={
        <>
          <Button variant="secondary" onClick={close} data-testid="sheet-find-options-cancel">
            {t('cancel')}
          </Button>
          <Button variant="primary" onClick={apply} data-testid="sheet-find-options-ok">
            {t('ok')}
          </Button>
        </>
      }
    >
      <div className="sheet-dialog-form sheet-find-options">
        <label className="sheet-dialog-row">
          <span>{t('findWithin')}</span>
          <Select value={options.within} onChange={(event) => set({ within: event.target.value === 'workbook' ? 'workbook' : 'sheet' })} data-testid="sheet-find-within">
            <option value="sheet">{t('findWithinSheet')}</option>
            <option value="workbook">{t('findWithinWorkbook')}</option>
          </Select>
        </label>
        <label className="sheet-dialog-row">
          <span>{t('findOrder')}</span>
          <Select value={options.byColumns ? 'columns' : 'rows'} onChange={(event) => set({ byColumns: event.target.value === 'columns' })} data-testid="sheet-find-order">
            <option value="rows">{t('findByRows')}</option>
            <option value="columns">{t('findByColumns')}</option>
          </Select>
        </label>
        <label className="sheet-dialog-row">
          <span>{t('findLookIn')}</span>
          <Select value={options.lookIn} onChange={(event) => set({ lookIn: event.target.value === 'values' ? 'values' : 'formulas' })} data-testid="sheet-find-look-in">
            <option value="formulas">{t('findFormulas')}</option>
            <option value="values">{t('findValues')}</option>
          </Select>
        </label>
        <Checkbox label={t('findWhole')} checked={options.wholeCell} onChange={(checked) => set({ wholeCell: checked })} testId="sheet-find-whole" />
        <div className="sheet-dialog-row">
          <Button variant="secondary" disabled={!text} onClick={() => void findAll()} data-testid="sheet-find-all">
            {t('findAll')}
          </Button>
          <span className="sheet-find-status" aria-live="polite" data-testid="sheet-find-status">
            {status}
          </span>
        </div>
        {hits && hits.length > 0 ? (
          // A result chosen (a click, or the arrow keys in the list) selects its cell.
          <ListBox
            className="sheet-function-list sheet-find-results"
            label={t('findAll')}
            rows={hits.map((hit) => ({
              key: `${hit.sheet}!${hit.cell}`,
              text: `${hit.sheet} ${hit.cell} ${hit.value}`,
              label: (
                <>
                  <span>{hit.sheet}</span>
                  <span>{hit.cell}</span>
                  <span>{hit.value}</span>
                </>
              ),
            }))}
            selected={[]}
            onSelect={(_, { key }) => {
              const hit = hits.find((one) => `${one.sheet}!${one.cell}` === key)
              if (hit) void run('select.set', { range: hit.cell, ...(hit.sheet ? { sheet: hit.sheet } : {}) })
            }}
            testId="sheet-find-results"
          />
        ) : null}
      </div>
    </Dialog>
  )
}
