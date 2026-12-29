import { useRef } from 'react';
import { useDialog } from '../../hooks/useDialog';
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

  useDialog(contentRef, onClose);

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
