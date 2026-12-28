import { useKitEditor } from '@kition/base/editor'
import { backToGrid, type SheetInfo } from './sheet'
import { askConfirm } from './SheetDialogs'

/**
 * Merges the selection with one of the merge commands, asked first when that clears a value: a
 * merge keeps only the upper-left cell's, so when two cells hold something, or one that is not the
 * upper-left. The engine is asked, since the editor's state may lag a selection just made.
 */
export function useMerge(info: SheetInfo) {
  const { run, query, t } = useKitEditor()
  const clears = async () => {
    const stats = await query<{ count?: number }>('select.stats', {})
    const filled = Number(stats?.count) || 0
    if (filled !== 1) return filled > 1
    // `B2:C4`, `B:C` or `2:4`: the first cell.
    const [, column, row] = /^([A-Z]*)(\d*)/.exec(info.selection) ?? []
    const first = await query<{ value?: unknown }>('cell.get', { cell: `${column || 'A'}${row || '1'}` })
    return first?.value == null || first.value === ''
  }
  return (command: string) => {
    const go = () => void run(command, {}).finally(backToGrid)
    void clears()
      .catch(() => true)
      .then((asks) => (asks ? askConfirm({ title: t('mergeTitle'), message: t('mergeConfirm'), testId: 'sheet-merge-confirm', onOk: go }) : go()))
  }
}
