/**
 * What the engine tells when the file that opened holds something the workbook does not, and when
 * an Excel file made of the workbook leaves something of it out (`lost_notice` and `LeftOut::notice`
 * of its `check`): the sentence, then what is lost, a line each.
 */
const LOST = /^(?:Not all of this file is in the workbook that opened,|The Excel file (?:does|may) not hold all of this workbook:)[^\n]*\n([\s\S]+)$/

/** How long it shows: it is read before a save may take the rest out of the file. */
export const LOSS_NOTICE_MS = 30_000

/** The notice `text` as a title and what is lost, `translate`d line by line, or `null` for another notice. */
export function lossNotice(text: string, translate: (line: string) => string): { title: string; description: string } | null {
  const lost = LOST.exec(text)
  if (!lost) return null
  return { title: translate(text.slice(0, text.indexOf('\n'))), description: lost[1].split('\n').map(translate).join(' · ') }
}
