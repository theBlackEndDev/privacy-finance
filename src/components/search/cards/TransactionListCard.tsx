import { TransactionListCardData, TransactionListItem } from '../../../types';
import { formatCurrency } from '../../../utils/formatCurrency';
import styles from './Cards.module.css';

// `spent` and `received` cover every match, not only the listed rows.
type Props = { data: TransactionListCardData & { spent?: number; received?: number } };

export function TransactionListCard({ data }: Props) {
  // Income and expenses are stored positive (`kind` gives the direction); transfer legs are signed.
  const fmt = ({ kind, amount }: TransactionListItem) => {
    if (kind === 'transfer') return (amount > 0 ? '+' : '') + formatCurrency(amount);
    return (kind === 'income' ? '+' : '-') + formatCurrency(Math.abs(amount));
  };
  const { spent = 0, received = 0 } = data;
  const recurring = data.transactions.some((tx) => tx.kind === 'recurring');
  const listed = data.transactions.length;
  const footer =
    spent > 0 && received > 0
      ? `Spent: ${formatCurrency(spent)} · Received: ${formatCurrency(received)}`
      : `${recurring ? 'Monthly total' : 'Total'}: ${formatCurrency(Math.abs(data.total))}`;
  return (
    <div className={styles.card}>
      <div className={styles.cardLabel}>{data.label}</div>
      <div className={styles.txList}>
        {data.transactions.map((tx) => (
          <div key={tx.id} className={styles.txRow}>
            <span className={styles.txDate}>{tx.date}</span>
            <span className={styles.txPayee}>{tx.payee || 'Unknown'}</span>
            {tx.categoryName && <span className={styles.txCategory}>{tx.categoryName}</span>}
            <span className={tx.kind === 'income' ? styles.txAmountIncome : styles.txAmount}>
              {fmt(tx)}
            </span>
          </div>
        ))}
      </div>
      <div className={styles.txFooter}>
        {data.count} transactions — {footer}
      </div>
      {data.count > listed && <div className={styles.meta}>Only the first {listed} are listed.</div>}
    </div>
  );
}
