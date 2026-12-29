import { useState, useCallback, useEffect, useRef } from 'react';
import { BudgetCategoryRow as RowData } from '../../types';
import { formatCurrency, parseCurrency } from '../../utils/formatCurrency';
import { cx } from '../../utils/classNames';
import { BudgetProgressBar } from './BudgetProgressBar';
import styles from './BudgetCategoryRow.module.css';

interface Props {
  row: RowData;
  onUpdateBudgeted: (itemId: string, cents: number) => void;
  onToggleRollover: (itemId: string, rollover: boolean) => void;
  onSelect?: (row: RowData) => void;
}

export function BudgetCategoryRow({ row, onUpdateBudgeted, onToggleRollover, onSelect }: Props) {
  const [editValue, setEditValue] = useState(() =>
    (row.budgeted / 100).toFixed(2)
  );
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (document.activeElement !== inputRef.current) {
      setEditValue((row.budgeted / 100).toFixed(2));
    }
  }, [row.budgeted]);

  const handleBlur = useCallback(() => {
    const cents = editValue.trim() === '' ? 0 : parseCurrency(editValue);
    if (cents === null || cents < 0) {
      setEditValue((row.budgeted / 100).toFixed(2));
    } else if (cents !== row.budgeted) {
      onUpdateBudgeted(row.itemId, cents);
    }
  }, [editValue, row.budgeted, row.itemId, onUpdateBudgeted]);

  const availableClass = row.available >= 0 ? styles.positive : styles.negative;

  const handleRowClick = useCallback(() => {
    onSelect?.(row);
  }, [onSelect, row]);

  return (
    <>
      <div
        className={cx(styles.row, onSelect ? styles.clickable : '')}
        role="row"
        onClick={handleRowClick}
      >
        <div className={styles.category} role="cell">
          <span className={styles.dot} style={{ background: row.categoryColor }} />
          {onSelect ? (
            // No onClick: the click bubbles to the row.
            <button type="button" className={styles.nameButton} aria-label={`${row.categoryName} details`}>
              {row.categoryName}
            </button>
          ) : (
            <span className={styles.name}>{row.categoryName}</span>
          )}
          {row.targetAmount != null && row.targetAmount > 0 && (
            <span className={styles.targetDot} title="Has spending target" />
          )}
        </div>
        <span className={styles.control} role="cell">
          <input
            ref={inputRef}
            className={styles.budgetedInput}
            type="text"
            value={editValue}
            onChange={(e) => setEditValue(e.target.value)}
            onClick={(e) => e.stopPropagation()}
            onBlur={handleBlur}
            onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur(); }}
            aria-label={`Budgeted amount for ${row.categoryName}`}
            data-testid={`budget-amount-${row.itemId}`}
          />
        </span>
        <span className={styles.amount} role="cell">{formatCurrency(row.spent)}</span>
        <span className={cx(styles.available, availableClass)} role="cell">
          {formatCurrency(row.available)}
        </span>
        <span className={styles.control} role="cell">
          <input
            type="checkbox"
            className={styles.rolloverToggle}
            checked={row.rollover}
            onChange={() => onToggleRollover(row.itemId, !row.rollover)}
            onClick={(e) => e.stopPropagation()}
            title="Enable rollover"
            aria-label={`Rollover for ${row.categoryName}`}
          />
        </span>
      </div>
      <div className={styles.progressCell} data-testid={`budget-progress-${row.itemId}`}>
        <BudgetProgressBar spent={row.spent} budgeted={row.budgeted + row.rolloverAmount} />
      </div>
    </>
  );
}
