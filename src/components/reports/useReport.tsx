import { ReactNode, useEffect, useState } from 'react';
import { Spinner } from '../ui/Spinner';

/**
 * Loads one report for a date range. `status` is the spinner or error to show
 * instead of the report, or null once the data for this range has arrived.
 */
export function useReport<T>(
  load: (startDate: string, endDate: string) => Promise<T>,
  startDate: string,
  endDate: string,
  what: string,
  errorClassName: string,
  onData?: (data: T) => void,
): { data: T | undefined; status: ReactNode } {
  const [result, setResult] = useState<{ range: string; data?: T; error?: string }>();
  const range = `${startDate}:${endDate}`;

  useEffect(() => {
    if (!startDate || !endDate) return;
    let cancelled = false;
    load(startDate, endDate).then((data) => {
      if (cancelled) return;
      setResult({ range, data });
      onData?.(data);
    }).catch((err) => {
      if (!cancelled) setResult({ range, error: String(err) });
    });
    return () => { cancelled = true; };
  }, [load, startDate, endDate, range, onData]);

  let status: ReactNode = null;
  if (startDate && endDate && result?.range !== range) {
    status = (
      <div style={{ display: 'flex', justifyContent: 'center', padding: 48 }}>
        <Spinner />
      </div>
    );
  } else if (result?.error) {
    status = <div className={errorClassName} role="alert">Failed to load {what}: {result.error}</div>;
  }
  return { data: result?.data, status };
}
