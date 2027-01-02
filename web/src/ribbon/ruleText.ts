/** What a conditional formatting rule says, in the editor's language: how Manage Rules lists it. */

export type Rule = { kind: string } & Record<string, unknown>
type Translate = (key: string, params?: Record<string, string | number>) => string

const WHOLE = ['blanks', 'noBlanks', 'errors', 'noErrors', 'duplicate', 'unique', 'colorScale', 'dataBar', 'iconSet']
const TEXT = ['containsText', 'notContainsText', 'beginsWith', 'endsWith']
const COMPARE = ['greaterThan', 'lessThan', 'greaterThanOrEqual', 'lessThanOrEqual', 'equal', 'notEqual', 'between', 'notBetween']

export function ruleText(rule: Rule, t: Translate): string {
  const given = (key: string) => String(rule[key] ?? '')
  if (WHOLE.includes(rule.kind)) return t(`rule:${rule.kind}`)
  if (TEXT.includes(rule.kind)) return t(`rule:${rule.kind}`, { text: given('text') })
  if (rule.kind === 'cellValue' && COMPARE.includes(given('operator'))) return t(`rule:${given('operator')}`, { value: given('value'), second: given('secondValue') })
  if (rule.kind === 'expression') return t('rule:expression', { formula: given('formula') })
  if (rule.kind === 'top') {
    // A share of the cells is kept as a ratio.
    const count = Number(rule.count)
    return t(rule.bottom ? 'rule:bottom' : 'rule:top', { count: rule.percent ? `${Number((count * 100).toFixed(4))}%` : String(count) })
  }
  if (rule.kind === 'aboveAverage') {
    const away = Number(rule.standardDeviations ?? 0)
    if (away) return t(rule.below ? 'rule:belowDeviations' : 'rule:aboveDeviations', { count: away })
    return t(`rule:${rule.below ? 'below' : 'above'}Average${rule.equal ? 'OrEqual' : ''}`)
  }
  if (rule.kind === 'timePeriod') return t('rule:timePeriod', { period: t(`period:${given('period')}`) })
  return t('rule:other')
}
