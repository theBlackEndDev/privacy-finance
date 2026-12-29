import { reportsApi } from '../../api/reports';
import { formatCurrency } from '../../utils/formatCurrency';
import { useReport } from './useReport';
import styles from './PayeeSpendingReport.module.css';

interface Props {
  startDate: string;
  endDate: string;
  onData?: (data: unknown) => void;
}

export function PayeeSpendingReport({ startDate, endDate, onData }: Props) {
  const { data = [], status } = useReport(reportsApi.getPayeeSpending, startDate, endDate, 'payee spending', styles.empty, onData);

  if (status) return status;

  if (data.length === 0) return <div className={styles.empty}>No payee spending data</div>;

  return (
    <div className={styles.table}>
      {data.map((row) => (
        <div key={row.payee} className={styles.tableRow}>
          <span className={styles.name}>{row.payee}</span>
          <span className={styles.count}>{row.count} txns</span>
          <span className={styles.amount}>{formatCurrency(row.total)}</span>
        </div>
      ))}
    </div>
  );
}
