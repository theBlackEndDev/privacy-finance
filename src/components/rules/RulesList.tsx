import { CategorizationRule } from '../../types';
import { cx } from '../../utils/classNames';
import { formatCurrency } from '../../utils/formatCurrency';
import { isCentsRule, shownPattern } from '../../utils/ruleAmount';
import styles from './RulesList.module.css';

interface RulesListProps {
  rules: CategorizationRule[];
  onEdit: (rule: CategorizationRule) => void;
  onDelete: (id: string) => void;
  onToggleActive: (rule: CategorizationRule) => void;
  onMove: (id: string, direction: 'up' | 'down') => void;
  onTest: (rule: CategorizationRule) => void;
}

const MATCH_TYPE_LABELS: Record<string, string> = {
  contains: 'Contains',
  starts_with: 'Starts with',
  ends_with: 'Ends with',
  exact: 'Exact',
  regex: 'Regex',
};

const FIELD_LABELS: Record<string, string> = {
  payee: 'Payee',
  description: 'Description',
  amount: 'Amount',
};

export function RulesList({ rules, onEdit, onDelete, onToggleActive, onMove, onTest }: RulesListProps) {
  return (
    <div className={styles.container}>
      <table className={styles.table}>
        <thead>
          <tr>
            <th style={{ width: '3rem' }}>#</th>
            <th>Name</th>
            <th>Match</th>
            <th>Pattern</th>
            <th>Applied</th>
            <th>Status</th>
            <th>Actions</th>
          </tr>
        </thead>
        <tbody>
          {rules.map((rule, idx) => (
            <tr key={rule.id} data-testid={`rule-row-${rule.id}`}>
              <td>
                <div className={styles.orderBtns}>
                  <button
                    className={styles.orderBtn}
                    disabled={idx === 0}
                    onClick={() => onMove(rule.id, 'up')}
                    title="Move up (higher priority)"
                    aria-label={`Move ${rule.name} up`}
                  >
                    ▲
                  </button>
                  <button
                    className={styles.orderBtn}
                    disabled={idx === rules.length - 1}
                    onClick={() => onMove(rule.id, 'down')}
                    title="Move down (lower priority)"
                    aria-label={`Move ${rule.name} down`}
                  >
                    ▼
                  </button>
                </div>
              </td>
              <td>{rule.name}</td>
              <td>
                <div className={styles.matchInfo}>
                  <span>{FIELD_LABELS[rule.matchField] ?? rule.matchField}</span>
                  <span className={styles.matchType}>
                    {MATCH_TYPE_LABELS[rule.matchType] ?? rule.matchType}
                  </span>
                </div>
              </td>
              <td>
                <span className={styles.pattern}>{shownPattern(rule)}</span>
                {isCentsRule(rule) && (
                  <div className={styles.matchType} data-testid="rule-cents-note">
                    {rule.matchType === 'exact'
                      ? `Older rule in cents: matches ${formatCurrency(Number(rule.pattern))}`
                      : 'Older rule: compared in cents'}
                  </div>
                )}
              </td>
              <td>
                <span className={styles.applyCount}>{rule.applyCount}</span>
              </td>
              <td>
                <button
                  type="button"
                  className={cx(styles.badge, rule.isActive ? styles.badgeActive : styles.badgeInactive)}
                  style={{ cursor: 'pointer' }}
                  onClick={() => onToggleActive(rule)}
                  title={rule.isActive ? 'Click to deactivate' : 'Click to activate'}
                  aria-label={rule.isActive ? `Active, deactivate rule ${rule.name}` : `Inactive, activate rule ${rule.name}`}
                >
                  {rule.isActive ? 'Active' : 'Inactive'}
                </button>
              </td>
              <td>
                <div className={styles.actions}>
                  <button className={styles.actionBtn} onClick={() => onTest(rule)} title="Test rule" aria-label={`Test rule ${rule.name}`} data-testid="rule-test-btn">
                    🔍
                  </button>
                  <button className={styles.actionBtn} onClick={() => onEdit(rule)} title="Edit" aria-label={`Edit rule ${rule.name}`}>
                    ✎
                  </button>
                  <button className={styles.actionBtn} onClick={() => onDelete(rule.id)} title="Delete" aria-label={`Delete rule ${rule.name}`}>
                    ✕
                  </button>
                </div>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
