import { useState } from 'react';
import { CategorizationRule, CreateRuleInput, MatchField, MatchType, Category } from '../../types';
import { Button } from '../ui/Button';
import { formatCurrency } from '../../utils/formatCurrency';
import { isAmountPattern, isCentsRule, shownPattern } from '../../utils/ruleAmount';
import styles from './RuleForm.module.css';

interface RuleFormProps {
  initial?: CategorizationRule;
  categories: Category[];
  onSubmit: (input: CreateRuleInput) => void;
  onCancel: () => void;
}

export function RuleForm({ initial, categories, onSubmit, onCancel }: RuleFormProps) {
  const [name, setName] = useState(initial?.name ?? '');
  const [matchField, setMatchField] = useState<MatchField>(initial?.matchField ?? 'payee');
  const [matchType, setMatchType] = useState<MatchType>(initial?.matchType ?? 'contains');
  const [pattern, setPattern] = useState(initial ? shownPattern(initial) : '');
  const [categoryId, setCategoryId] = useState(initial?.categoryId ?? '');
  const [patternError, setPatternError] = useState('');

  // The backend keeps an untouched rule's pattern as stored, so these need no check.
  const unchanged = initial !== undefined && matchField === initial.matchField
    && matchType === initial.matchType && pattern.trim() === shownPattern(initial);
  const keepsCents = unchanged && isCentsRule(initial);

  function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!name.trim() || !pattern.trim() || !categoryId) return;
    if (!unchanged && matchField === 'amount' && matchType !== 'regex' && !isAmountPattern(pattern)) {
      setPatternError('Enter an amount as a number, like 12, 12.00 or 1,200.50.');
      return;
    }
    onSubmit({ name: name.trim(), matchField, matchType, pattern: pattern.trim(), categoryId });
  }

  const expenseCategories = categories.filter((c) => !c.isArchived);

  return (
    <form className={styles.form} onSubmit={handleSubmit}>
      <div className={styles.field}>
        <label htmlFor="rule-name">Rule Name</label>
        <input
          type="text"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="e.g. Netflix → Subscriptions"
          required
          id="rule-name" data-testid="rule-name-input"
        />
      </div>

      <div className={styles.row}>
        <div className={styles.field}>
          <label htmlFor="rule-field">Match Field</label>
          <select value={matchField} onChange={(e) => { setMatchField(e.target.value as MatchField); setPatternError(''); }} id="rule-field" data-testid="rule-field-select">
            <option value="payee">Payee</option>
            <option value="description">Description</option>
            <option value="amount">Amount</option>
          </select>
        </div>

        <div className={styles.field}>
          <label htmlFor="rule-match-type">Match Type</label>
          <select value={matchType} onChange={(e) => { setMatchType(e.target.value as MatchType); setPatternError(''); }} id="rule-match-type" data-testid="rule-match-type-select">
            <option value="contains">Contains</option>
            <option value="starts_with">Starts With</option>
            <option value="ends_with">Ends With</option>
            <option value="exact">Exact Match</option>
            <option value="regex">Regex</option>
          </select>
        </div>
      </div>

      <div className={styles.field}>
        <label htmlFor="rule-pattern">Pattern</label>
        <input
          type="text"
          value={pattern}
          onChange={(e) => { setPattern(e.target.value); setPatternError(''); }}
          placeholder={matchField === 'amount'
            ? (matchType === 'regex' ? 'e.g. ^12\\.' : 'e.g. 12.00')
            : (matchType === 'regex' ? 'e.g. netflix\\s*\\d+' : 'e.g. NETFLIX')}
          required
          id="rule-pattern" data-testid="rule-pattern-input"
          aria-invalid={patternError !== ''}
          aria-describedby={patternError ? 'rule-pattern-error' : keepsCents ? 'rule-pattern-cents' : undefined}
        />
        {patternError && (
          <div id="rule-pattern-error" role="alert" className={styles.error} data-testid="rule-pattern-error">
            {patternError}
          </div>
        )}
        {keepsCents && (
          <div id="rule-pattern-cents" className={styles.note} data-testid="rule-pattern-cents-note">
            This older rule compares amounts in cents (1200 means {formatCurrency(1200)}). It stays that
            way until you change the pattern or match type. A changed pattern is read as dollars.
          </div>
        )}
      </div>

      <div className={styles.field}>
        <label htmlFor="rule-category">Assign Category</label>
        <select value={categoryId} onChange={(e) => setCategoryId(e.target.value)} required id="rule-category" data-testid="rule-category-select">
          <option value="">Select a category...</option>
          {expenseCategories.map((cat) => (
            <option key={cat.id} value={cat.id}>
              {cat.name}
            </option>
          ))}
        </select>
      </div>

      <div className={styles.actions}>
        <Button type="button" onClick={onCancel}>
          Cancel
        </Button>
        <Button type="submit" data-testid="rule-submit-btn">
          {initial ? 'Update Rule' : 'Create Rule'}
        </Button>
      </div>
    </form>
  );
}
