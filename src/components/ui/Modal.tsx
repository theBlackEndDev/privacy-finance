import { useEffect, useRef, useCallback } from 'react';
import styles from './Modal.module.css';

interface ModalProps {
  title: string;
  onClose: () => void;
  children: React.ReactNode;
}

let modalIdCounter = 0;

export function Modal({ title, onClose, children }: ModalProps) {
  const contentRef = useRef<HTMLDivElement>(null);
  const titleIdRef = useRef(`modal-title-${++modalIdCounter}`);

  const handleKeyDown = useCallback((e: KeyboardEvent) => {
    // Only the top dialog (last in the DOM) reacts. defaultPrevented means someone above took the key.
    const open = document.querySelectorAll('[data-modal-content]');
    if (e.defaultPrevented || open[open.length - 1] !== contentRef.current) return;

    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
      return;
    }

    // Focus trap: Tab/Shift+Tab cycle within modal
    if (e.key === 'Tab') {
      const modal = contentRef.current;
      if (!modal) return;

      const focusable = Array.from(modal.querySelectorAll<HTMLElement>(
        'button, [href], input, select, textarea, [tabindex]'
      )).filter((el) => !el.matches(':disabled') && el.getAttribute('tabindex') !== '-1');
      if (focusable.length === 0) return;

      const first = focusable[0];
      const last = focusable[focusable.length - 1];

      const outside = !modal.contains(document.activeElement);
      if (e.shiftKey) {
        if (outside || document.activeElement === first || document.activeElement === modal) {
          e.preventDefault();
          last.focus();
        }
      } else {
        if (outside || document.activeElement === last || document.activeElement === modal) {
          e.preventDefault();
          first.focus();
        }
      }
    }
  }, [onClose]);

  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    contentRef.current?.focus();
    return () => {
      previous?.focus();
    };
  }, []);

  useEffect(() => {
    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('keydown', handleKeyDown);
    };
  }, [handleKeyDown]);

  return (
    <div className={styles.overlay} onClick={(e) => e.target === e.currentTarget && onClose()} data-testid="modal">
      <div
        className={styles.content}
        ref={contentRef}
        data-modal-content
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleIdRef.current}
      >
        <div className={styles.header}>
          <span id={titleIdRef.current} className={styles.title}>{title}</span>
          <button className={styles.closeBtn} onClick={onClose} aria-label="Close dialog" data-testid="modal-close">&times;</button>
        </div>
        <div className={styles.body}>{children}</div>
      </div>
    </div>
  );
}
