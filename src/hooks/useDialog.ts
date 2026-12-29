import { RefObject, useEffect, useRef, useState } from 'react';

/**
 * Keyboard behaviour of a modal dialog: initial focus, focus trap, Escape and
 * focus return. The dialog element needs `data-modal-content` and `tabIndex={-1}`.
 */
export function useDialog(ref: RefObject<HTMLElement | null>, onClose: () => void) {
  // Read while rendering: an autoFocus field takes focus before the effects run.
  const [focusedBeforeOpen] = useState(() => document.activeElement as HTMLElement | null);
  const lastInside = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    const active = document.activeElement as HTMLElement | null;
    const hasFocus = dialog.contains(active);
    const previous = hasFocus ? focusedBeforeOpen : active;
    if (!hasFocus) (lastInside.current ?? dialog).focus();
    return () => {
      // StrictMode runs this effect twice; remember the field to give focus back to.
      const current = document.activeElement as HTMLElement | null;
      if (dialog.contains(current)) lastInside.current = current;
      previous?.focus();
    };
  }, [ref, focusedBeforeOpen]);

  useEffect(() => {
    function handleKeyDown(e: KeyboardEvent) {
      // Only the top dialog (last in the DOM) reacts. defaultPrevented means someone above took the key.
      const dialog = ref.current;
      const open = document.querySelectorAll('[data-modal-content]');
      if (!dialog || e.defaultPrevented || open[open.length - 1] !== dialog) return;

      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
        return;
      }

      // Focus trap: Tab/Shift+Tab cycle within the dialog
      if (e.key === 'Tab') {
        const focusable = Array.from(dialog.querySelectorAll<HTMLElement>(
          'button, [href], input, select, textarea, [tabindex]'
        )).filter((el) => !el.matches(':disabled') && el.getAttribute('tabindex') !== '-1');
        if (focusable.length === 0) return;

        const first = focusable[0];
        const last = focusable[focusable.length - 1];
        const active = document.activeElement;
        const edge = e.shiftKey ? first : last;
        if (!dialog.contains(active) || active === edge || active === dialog) {
          e.preventDefault();
          (e.shiftKey ? last : first).focus();
        }
      }
    }

    document.addEventListener('keydown', handleKeyDown);
    return () => document.removeEventListener('keydown', handleKeyDown);
  }, [ref, onClose]);
}
