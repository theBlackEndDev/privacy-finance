import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { TagPicker } from '../TagPicker';
import { Modal } from '../../ui/Modal';
import { ToastProvider } from '../../ui/Toast';

const create = vi.fn();
vi.mock('../../../api/tags', () => ({
  tagsApi: {
    getAll: () => Promise.resolve([{ id: 't1', name: 'Travel', color: null }]),
    create: (input: unknown) => create(input),
  },
}));

const onTagsChange = vi.fn();
const onClose = vi.fn();
const onSubmit = vi.fn((e: React.FormEvent) => e.preventDefault());

async function openPicker() {
  render(
    <ToastProvider>
      <Modal title="Edit" onClose={onClose}>
        <form onSubmit={onSubmit}>
          <TagPicker selectedTags={[]} onTagsChange={onTagsChange} />
          <button type="submit">Save</button>
        </form>
      </Modal>
    </ToastProvider>,
  );
  const trigger = screen.getByRole('button', { name: '+ Add tag' });
  await userEvent.click(trigger);
  await screen.findByRole('option', { name: 'Travel' });
  return trigger;
}

describe('TagPicker keyboard', () => {
  beforeEach(() => vi.clearAllMocks());

  it.each(['{Enter}', ' '])('toggles an option with %j without submitting the form', async (key) => {
    await openPicker();
    await userEvent.tab();
    expect(screen.getByRole('option', { name: 'Travel' })).toHaveFocus();
    await userEvent.keyboard(key);
    expect(onTagsChange).toHaveBeenCalledWith([{ id: 't1', name: 'Travel', color: null }]);
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it('creates a tag from the keyboard', async () => {
    create.mockResolvedValue({ id: 't2', name: 'Work', color: null });
    await openPicker();
    await userEvent.keyboard('Work{Enter}');
    expect(onSubmit).not.toHaveBeenCalled();

    screen.getByRole('button', { name: /Create/ }).focus();
    await userEvent.keyboard('{Enter}');
    expect(create).toHaveBeenCalledWith({ name: 'Work' });
  });

  it('closes only the menu on Escape, then the dialog on the next one', async () => {
    const trigger = await openPicker();
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
    expect(trigger).toHaveFocus();

    await userEvent.keyboard('{Escape}');
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('closes only the menu when focus has left the picker', async () => {
    await openPicker();
    // WebKit does not focus clicked elements, so focus can land on the dialog itself.
    screen.getByRole('dialog').focus();
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });
});
