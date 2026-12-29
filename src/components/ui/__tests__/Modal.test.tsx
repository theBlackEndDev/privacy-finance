import { StrictMode, useState } from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { Modal } from '../Modal';

function twoDialogs(closeLower: () => void, closeTop: () => void) {
  return (
    <>
      <Modal title="Lower" onClose={closeLower}><button>lower button</button></Modal>
      <Modal title="Top" onClose={closeTop}><button>top button</button></Modal>
    </>
  );
}

function WithOpener({ autoFocus }: { autoFocus: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button onClick={() => setOpen(true)}>open</button>
      {open && (
        <Modal title="Form" onClose={() => setOpen(false)}>
          <input aria-label="name" autoFocus={autoFocus} />
        </Modal>
      )}
    </>
  );
}

describe('Modal', () => {
  it.each([
    ['the autoFocus field', true],
    ['the dialog', false],
  ])('focuses %s on open and returns focus on close', async (_, autoFocus) => {
    render(<WithOpener autoFocus={autoFocus} />, { wrapper: StrictMode });
    await userEvent.click(screen.getByText('open'));
    expect(autoFocus ? screen.getByLabelText('name') : screen.getByRole('dialog')).toHaveFocus();

    await userEvent.keyboard('{Escape}');
    expect(screen.getByText('open')).toHaveFocus();
  });

  it('closes only the top dialog on Escape, even after the lower one re-renders', () => {
    const closeLower = vi.fn();
    const closeTop = vi.fn();
    const { rerender } = render(twoDialogs(() => closeLower(), closeTop));
    // A new onClose identity re-registers the lower listener after the top one.
    rerender(twoDialogs(() => closeLower(), closeTop));

    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(closeTop).toHaveBeenCalledTimes(1);
    expect(closeLower).not.toHaveBeenCalled();
  });

  it('keeps Tab inside the top dialog', async () => {
    render(twoDialogs(() => {}, () => {}));
    const [, topClose] = screen.getAllByTestId('modal-close');
    const topButton = screen.getByText('top button');

    for (const expected of [topClose, topButton, topClose]) {
      await userEvent.tab();
      expect(expected).toHaveFocus();
    }
    await userEvent.tab({ shift: true });
    expect(topButton).toHaveFocus();
  });

  it('skips disabled elements when wrapping focus', async () => {
    render(
      <Modal title="One" onClose={() => {}}>
        <input aria-label="name" />
        <button disabled>Save</button>
      </Modal>,
    );
    screen.getByLabelText('name').focus();
    await userEvent.tab();
    expect(screen.getByTestId('modal-close')).toHaveFocus();
    await userEvent.tab({ shift: true });
    expect(screen.getByLabelText('name')).toHaveFocus();
  });
});
