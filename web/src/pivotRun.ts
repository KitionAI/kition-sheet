import type { KitEditor } from '@kition/base/editor'
import type { PivotStep } from './pivotFields'
import { askConfirm } from './SheetDialogs'

/** What the engine says when a pivot table would grow over cells that hold something. */
const OVER_CELLS = /There's already data in (.+?)\. Do you want to replace it\?/

/**
 * Runs a step on a pivot table, as one step to undo. A table that would grow over cells with something in them asks the
 * person first. True when it was done, or is asked about; false when it was refused, which a notice says.
 */
export async function runPivot({ session, report, t }: Pick<KitEditor, 'session' | 'report' | 't'>, { command, params }: PivotStep): Promise<boolean> {
  try {
    await session.run(command, params)
    return true
  } catch (error) {
    const cell = OVER_CELLS.exec(error instanceof Error ? error.message : String(error))?.[1]
    if (cell == null || params.replace === true) {
      report(t('commandFailed'), error)
      return false
    }
    askConfirm({ title: t('pivotReplaceTitle'), message: t('pivotReplace', { cell }), testId: 'sheet-pivot-replace', onOk: () => void runPivot({ session, report, t }, { command, params: { ...params, replace: true } }) })
    return true
  }
}
