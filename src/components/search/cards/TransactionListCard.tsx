import { TransactionListCardData, TransactionListItem } from '../../../types';
import { formatCurrency } from '../../../utils/formatCurrency';
import styles from './Cards.module.css';

export function TransactionListCard({ data }: { data: TransactionListCardData }) {
  // Income and expenses are stored positive (`kind` gives the direction); transfer legs are signed.
  const fmt = ({ kind, amount }: TransactionListItem) => {
    if (kind === 'transfer') return (amount > 0 ? '+' : '') + formatCurrency(amount);
    return (kind === 'income' ? '+' : '-') + formatCurrency(Math.abs(amount));
  };
  const sumOf = (kind: string) =>
    data.transactions.filter((tx) => tx.kind === kind).reduce((sum, tx) => sum + Math.abs(tx.amount), 0);
  const spent = sumOf('expense');
  const received = sumOf('income');
  const footer =
    spent > 0 && received > 0
      ? `Spent: ${formatCurrency(spent)} · Received: ${formatCurrency(received)}`
      : `${sumOf('recurring') > 0 ? 'Monthly total' : 'Total'}: ${formatCurrency(Math.abs(data.total))}`;
  return (
    <div className={styles.card}>
      <div className={styles.cardLabel}>{data.label}</div>
      <div className={styles.txList}>
        {data.transactions.slice(0, 10).map((tx) => (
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
    </div>
  );
}
