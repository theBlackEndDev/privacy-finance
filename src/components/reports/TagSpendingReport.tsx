import { reportsApi } from '../../api/reports';
import { formatCurrency } from '../../utils/formatCurrency';
import { useReport } from './useReport';
import styles from './TagSpendingReport.module.css';

interface Props {
  startDate: string;
  endDate: string;
  onData?: (data: unknown) => void;
}

export function TagSpendingReport({ startDate, endDate, onData }: Props) {
  const { data = [], status } = useReport(reportsApi.getTagSpending, startDate, endDate, 'tag spending', styles.empty, onData);

  if (status) return status;

  if (data.length === 0) return <div className={styles.empty}>No tag spending data</div>;

  return (
    <div className={styles.table}>
      {data.map((row) => (
        <div key={row.tagId} className={styles.tableRow}>
          <span className={styles.dot} style={{ background: row.tagColor ?? '#0d9488' }} />
          <span className={styles.name}>{row.tagName}</span>
          <span className={styles.amount}>{formatCurrency(row.total)}</span>
        </div>
      ))}
    </div>
  );
}
