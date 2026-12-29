import { ReconciliationItemDetail } from '../../types';
import { formatCurrency } from '../../utils/formatCurrency';
import { formatDate } from '../../utils/formatDate';
import { cx } from '../../utils/classNames';
import styles from './ReconciliationRow.module.css';

interface Props {
  item: ReconciliationItemDetail;
  onToggle: (transactionId: string) => void;
}

export function ReconciliationRow({ item, onToggle }: Props) {
  // Expenses are stored positive; income and transfer legs already carry their sign.
  const signed = item.kind === 'expense' ? -item.amount : item.amount;

  return (
    <div className={styles.row}>
      <input
        type="checkbox"
        className={styles.checkbox}
        checked={item.isReconciled}
        onChange={() => onToggle(item.transactionId)}
        aria-label={`Reconcile ${item.payee || 'transaction'} on ${item.date}`}
      />
      <span className={styles.date}>{formatDate(item.date)}</span>
      <span className={styles.payee}>{item.payee || '(no payee)'}</span>
      <span className={styles.kind}>{item.kind}</span>
      <span className={cx(styles.amount, signed >= 0 ? styles.income : styles.expense)}>
        {formatCurrency(signed)}
      </span>
    </div>
  );
}
