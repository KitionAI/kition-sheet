import { useEffect, useRef, useState } from 'react'
import { Checkbox, Select, toast, useFrameFind, useKitEditor, type FindOptionsOfKit, type KitEditor } from '@kition/base/editor'
import { ListBox } from '@kition/tessera/ui'
import { backToGrid } from './sheet'

type Options = { within: 'sheet' | 'workbook'; byColumns: boolean; lookIn: 'formulas' | 'values'; wholeCell: boolean }
type Hit = { sheet: string | null; cell: string; value: string }
type Results = { text: string; hits: Hit[] }

/** The frame supplies the query and common flags. The engine keeps the workbook's search settings. */
export function useSheetFind({ session, query, run, t }: KitEditor): FindOptionsOfKit {
  const [open, setOpen] = useState(false)
  const [options, setOptions] = useState<Options | null>(null)
  const [results, setResults] = useState<Results | null>(null)
  const request = useRef(0)
  useEffect(() => {
    let current = true
    setOptions(null)
    setResults(null)
    if (open && session.doc) {
      void query<Options>('edit.findOptions').then((saved) => {
        if (current) setOptions(saved)
      })
    }
    return () => {
      current = false
      request.current++
    }
  }, [open, session.doc, query])

  const clearResults = () => {
    request.current++
    setResults(null)
  }
  const change = (values: Partial<Options>) => {
    clearResults()
    setOptions((previous) => previous && { ...previous, ...values })
    void run('edit.findOptions', values)
  }
  return {
    options: options && <FindOptions options={options} change={change} results={results} />,
    params: () => {
      // A new search supersedes the previous list, even if its Find All is still running.
      clearResults()
      return options ?? {}
    },
    onFindAll: async (text, params) => {
      const id = ++request.current
      const answer = await query<{ results: Hit[] }>('edit.find', { ...params, text, all: true })
      if (id === request.current) setResults({ text, hits: answer?.results ?? [] })
    },
    onOpenChange: (shown) => {
      setOpen(shown)
      if (!shown) backToGrid()
    },
    onMatch: (match) => {
      if (!match) clearResults()
      if (match?.all === true && typeof match.replaced === 'number') toast('info', match.replaced > 0 ? t('replaceDone', { count: match.replaced }) : t('replaceNone'))
    },
  }
}

function FindOptions({ options, change, results }: { options: Options; change: (values: Partial<Options>) => void; results: Results | null }) {
  const { run, t } = useKitEditor()
  const find = useFrameFind()
  const hits = results?.text === find?.query ? results?.hits : null
  const set = (values: Partial<Options>) => {
    change(values)
    if (find?.query) find.setQuery(find.query)
  }
  return (
    <div className="sheet-find-options" data-testid="sheet-find-options">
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
      {hits && (
        <span className="sheet-find-status" aria-live="polite" data-testid="sheet-find-status">
          {hits.length ? t('findCount', { count: hits.length }) : t('findNone', { what: results?.text ?? '' })}
        </span>
      )}
      {hits && hits.length > 0 && (
        <ListBox
          className="sheet-function-list sheet-find-results"
          label={t('commonFindAll')}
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
      )}
    </div>
  )
}
