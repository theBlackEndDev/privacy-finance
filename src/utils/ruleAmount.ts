import { CategorizationRule } from '../types';

// Mirrors src-tauri/src/commands/rules.rs.
type Rule = Pick<CategorizationRule, 'matchField' | 'matchType' | 'pattern'>;

/** True for a rule saved before amount patterns were dollars: it is still compared in cents. */
export function isCentsRule({ matchField, matchType, pattern }: Rule): boolean {
  if (matchField !== 'amount') return false;
  return matchType === 'regex' ? !pattern.startsWith('$') : /^\d+$/.test(pattern);
}

/** The leading '$' on a stored amount pattern marks it as dollars; it is not shown. */
export function shownPattern({ matchField, pattern }: Rule): string {
  return matchField === 'amount' ? pattern.replace(/^\$/, '') : pattern;
}

export function isAmountPattern(pattern: string): boolean {
  const text = pattern.trim().replace(/^\$\s*/, '');
  return /^(\d{1,3}(,\d{3})+|\d*)(\.\d{0,2})?$/.test(text) && /\d/.test(text);
}
