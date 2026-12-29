import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { CategoryForm } from '../CategoryForm';
import type { Category } from '../../../types';

const groups = ['Bills', 'Fun'].map((name, i) => ({ id: `g${i}`, name, sortOrder: i, createdAt: '', updatedAt: '' }));
const rent: Category = {
  id: 'c', name: 'Rent', color: '#000', icon: 'folder', type: 'expense', sortOrder: 0,
  isArchived: false, groupId: 'g1', createdAt: '', updatedAt: '',
};

function setup(category?: Category, onSave = vi.fn((_input: unknown) => Promise.resolve())) {
  const onClose = vi.fn();
  render(<CategoryForm category={category} groups={groups} onSave={onSave} onClose={onClose} />);
  return { onSave, onClose };
}

const select = () => screen.getByTestId('cat-group-select');
const submit = () => userEvent.click(screen.getByTestId('cat-submit-btn'));
const typeName = () => userEvent.type(screen.getByTestId('cat-name-input'), 'Vet');

describe('CategoryForm group', () => {
  it('offers No group, every group and a new group', () => {
    setup();
    expect([...select().querySelectorAll('option')].map((o) => o.textContent))
      .toEqual(['No group', 'Bills', 'Fun', '+ New group…']);
    expect(screen.queryByTestId('cat-new-group-input')).not.toBeInTheDocument();
  });

  it('saves the picked group', async () => {
    const { onSave } = setup();
    await typeName();
    await userEvent.selectOptions(select(), 'Fun');
    await submit();
    expect(onSave).toHaveBeenCalledWith(expect.objectContaining({ name: 'Vet', type: 'expense', groupId: 'g1' }));
  });

  it('preselects the current group and can clear it', async () => {
    const { onSave } = setup(rent);
    expect(select()).toHaveValue('g1');
    await userEvent.selectOptions(select(), 'No group');
    await submit();
    expect(onSave).toHaveBeenCalledWith(expect.objectContaining({ groupId: null }));
  });

  it('sends a new group with the category in one call', async () => {
    const { onSave } = setup();
    await typeName();
    await userEvent.selectOptions(select(), '+ New group…');
    await submit();
    expect(screen.getByText('Group name is required')).toBeInTheDocument();
    expect(onSave).not.toHaveBeenCalled();

    await userEvent.type(screen.getByTestId('cat-new-group-input'), ' Pets ');
    await submit();
    expect(onSave).toHaveBeenCalledExactlyOnceWith({ name: 'Vet', type: 'expense', color: '#0d9488', newGroupName: 'Pets' });
  });

  it('keeps what was typed when saving fails', async () => {
    const { onClose } = setup(undefined, vi.fn(() => Promise.reject('A group named "Fun" already exists')));
    await typeName();
    await userEvent.selectOptions(select(), '+ New group…');
    await userEvent.type(screen.getByTestId('cat-new-group-input'), 'Fun');
    await submit();
    expect(screen.getByText(/already exists/)).toBeInTheDocument();
    expect(screen.getByTestId('cat-name-input')).toHaveValue('Vet');
    expect(screen.getByTestId('cat-new-group-input')).toHaveValue('Fun');
    expect(onClose).not.toHaveBeenCalled();
  });

  it('has no group field for income and sends no group', async () => {
    const { onSave } = setup(rent);
    await userEvent.selectOptions(screen.getByTestId('cat-type-select'), 'Income');
    expect(screen.queryByTestId('cat-group-select')).not.toBeInTheDocument();
    await submit();
    expect(onSave).toHaveBeenCalledExactlyOnceWith({ name: 'Rent', type: 'income', color: '#000' });
  });
});
