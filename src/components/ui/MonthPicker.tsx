import { useEffect, useRef, useState } from 'react';
import { cx } from '../../utils/classNames';
import styles from './MonthPicker.module.css';

const MONTH_NAMES = [
  'January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December',
];

const COLUMNS = 4;
const ARROW_STEPS: Record<string, number> = {
  ArrowLeft: -1,
  ArrowRight: 1,
  ArrowUp: -COLUMNS,
  ArrowDown: COLUMNS,
};

function toValue(year: number, monthIndex: number): string {
  return `${year}-${String(monthIndex + 1).padStart(2, '0')}`;
}

interface Props {
  /** 'YYYY-MM' */
  value: string;
  onChange: (value: string) => void;
  testId?: string;
}

/** Year and month only. WKWebView renders <input type="month"> as a plain text box. */
export function MonthPicker({ value, onChange, testId }: Props) {
  const [year, month] = value.split('-').map(Number);
  const selectedIndex = month - 1;
  const [open, setOpen] = useState(false);
  const [viewYear, setViewYear] = useState(year);
  const [focusIndex, setFocusIndex] = useState(selectedIndex);
  const wrapperRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const monthRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const today = new Date();

  useEffect(() => {
    if (!open) return;
    monthRefs.current[selectedIndex]?.focus();

    function handleClickOutside(e: MouseEvent) {
      if (!wrapperRef.current?.contains(e.target as Node)) setOpen(false);
    }
    document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, [open, selectedIndex]);

  function toggle() {
    setViewYear(year);
    setFocusIndex(selectedIndex);
    setOpen((o) => !o);
  }

  function close() {
    setOpen(false);
    triggerRef.current?.focus();
  }

  function choose(newValue: string) {
    onChange(newValue);
    close();
  }

  function handleKeyDown(e: React.KeyboardEvent) {
    if (open && e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  }

  function handleGridKeyDown(e: React.KeyboardEvent) {
    const step = ARROW_STEPS[e.key];
    if (!step) return;
    e.preventDefault();
    const next = focusIndex + step;
    if (next >= 0 && next < MONTH_NAMES.length) monthRefs.current[next]?.focus();
  }

  // Tabbing out closes. A null target is a click on something unfocusable: mousedown handles that.
  function handleBlur(e: React.FocusEvent) {
    if (e.relatedTarget && !e.currentTarget.contains(e.relatedTarget)) setOpen(false);
  }

  return (
    <div className={styles.wrapper} ref={wrapperRef} onKeyDown={handleKeyDown} onBlur={handleBlur}>
      <button
        type="button"
        ref={triggerRef}
        className={styles.trigger}
        onClick={toggle}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={`Month: ${MONTH_NAMES[selectedIndex]} ${year}`}
        data-testid={testId}
      >
        {MONTH_NAMES[selectedIndex]} {year}
        <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" aria-hidden="true">
          <rect x="2" y="3" width="12" height="11" rx="1.5" />
          <path d="M2 6.5h12M5 1.5v3M11 1.5v3" />
        </svg>
      </button>
      {open && (
        // preventDefault keeps focus where it is when the popover is clicked.
        <div className={styles.popover} role="dialog" aria-label="Choose month" onMouseDown={(e) => e.preventDefault()}>
          <div className={styles.yearRow}>
            <button type="button" className={styles.btn} onClick={() => setViewYear(viewYear - 1)} aria-label="Previous year">‹</button>
            <span className={styles.year} aria-live="polite">{viewYear}</span>
            <button type="button" className={styles.btn} onClick={() => setViewYear(viewYear + 1)} aria-label="Next year">›</button>
          </div>
          <div className={styles.grid} role="group" aria-label={`Months of ${viewYear}`} onKeyDown={handleGridKeyDown}>
            {MONTH_NAMES.map((name, i) => {
              const selected = viewYear === year && i === selectedIndex;
              const current = viewYear === today.getFullYear() && i === today.getMonth();
              return (
                <button
                  type="button"
                  key={name}
                  ref={(el) => { monthRefs.current[i] = el; }}
                  className={cx(styles.btn, current && styles.current, selected && styles.selected)}
                  tabIndex={i === focusIndex ? 0 : -1}
                  onFocus={() => setFocusIndex(i)}
                  onClick={() => choose(toValue(viewYear, i))}
                  aria-label={name}
                  aria-pressed={selected}
                  aria-current={current ? 'date' : undefined}
                >
                  {name.slice(0, 3)}
                </button>
              );
            })}
          </div>
          <button type="button" className={cx(styles.btn, styles.thisMonth)} onClick={() => choose(toValue(today.getFullYear(), today.getMonth()))}>
            This month
          </button>
        </div>
      )}
    </div>
  );
}
