import { KeyboardEvent, MouseEvent, useState, useCallback, useEffect, useId, useRef } from 'react';
import { flushSync } from 'react-dom';
import { BudgetCategoryRow as RowData } from '../../types';
import { formatCurrency } from '../../utils/formatCurrency';
import { isAmountMath, parseAmountEntry } from '../../utils/amountEntry';
import { cx } from '../../utils/classNames';
import { BudgetProgressBar } from './BudgetProgressBar';
import styles from './BudgetCategoryRow.module.css';

const toInput = (cents: number) => (cents / 100).toFixed(2);

interface Props {
  row: RowData;
  /** Resolves to false when the amount could not be saved. */
  onUpdateBudgeted: (itemId: string, cents: number) => void | Promise<boolean>;
  onToggleRollover: (itemId: string, rollover: boolean) => void;
  onSelect?: (row: RowData) => void;
}

export function BudgetCategoryRow({ row, onUpdateBudgeted, onToggleRollover, onSelect }: Props) {
  const [editValue, setEditValue] = useState(() => toInput(row.budgeted));
  const inputRef = useRef<HTMLInputElement>(null);
  // The + or - button that started the edit, which gets the focus back.
  const openerRef = useRef<HTMLButtonElement | null>(null);
  const previewId = useId();

  useEffect(() => {
    if (document.activeElement !== inputRef.current) {
      setEditValue(toInput(row.budgeted));
    }
  }, [row.budgeted]);

  const result = parseAmountEntry(editValue, row.budgeted);
  const isValid = result !== null && result >= 0;
  const showPreview = isAmountMath(editValue);

  async function handleBlur() {
    openerRef.current = null;
    if (!isValid || result === row.budgeted) {
      setEditValue(toInput(row.budgeted));
      return;
    }
    setEditValue(toInput(result));
    if (await onUpdateBudgeted(row.itemId, result) === false) {
      setEditValue(toInput(row.budgeted));
    }
  }

  function handleKeyDown(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === 'Escape') {
      flushSync(() => setEditValue(toInput(row.budgeted)));
    } else if (e.key !== 'Enter' || !isValid) {
      return;
    }
    // Leaving the field saves it.
    if (openerRef.current) {
      e.preventDefault();
      openerRef.current.focus();
    } else {
      e.currentTarget.blur();
    }
  }

  function startMath(e: MouseEvent<HTMLButtonElement>, sign: '+' | '-') {
    e.stopPropagation();
    const input = inputRef.current;
    if (!input) return;
    const from = document.activeElement === input && isValid ? result : row.budgeted;
    const text = `${toInput(from)} ${sign} `;
    flushSync(() => setEditValue(text));
    input.focus();
    input.setSelectionRange(text.length, text.length);
    openerRef.current = e.currentTarget;
  }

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
        <span className={styles.budgetedControl} role="cell">
          {([['-', '\u2212', 'Subtract from'], ['+', '+', 'Add to']] as const).map(([sign, symbol, label]) => (
            <button
              key={sign}
              type="button"
              className={styles.mathButton}
              // Keeps the focus in the field, so an amount being typed isn't saved first.
              onMouseDown={(e) => e.preventDefault()}
              onClick={(e) => startMath(e, sign)}
              title={`${label} this budget`}
              aria-label={`${label} ${row.categoryName} budget`}
            >
              {symbol}
            </button>
          ))}
          <input
            ref={inputRef}
            className={styles.budgetedInput}
            type="text"
            value={editValue}
            onChange={(e) => setEditValue(e.target.value)}
            onClick={(e) => e.stopPropagation()}
            onBlur={handleBlur}
            onKeyDown={handleKeyDown}
            aria-label={`Budgeted amount for ${row.categoryName}`}
            aria-invalid={!isValid}
            aria-describedby={showPreview ? previewId : undefined}
            data-testid={`budget-amount-${row.itemId}`}
          />
          {showPreview && (
            <span id={previewId} role="status" className={cx(styles.preview, isValid ? '' : styles.previewError)}>
              {isValid
                ? `= ${formatCurrency(result)}`
                : result === null ? 'Try +50 or -20' : `Can't go below ${formatCurrency(0)}`}
            </span>
          )}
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
