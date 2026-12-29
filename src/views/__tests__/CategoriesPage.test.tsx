import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { CategoriesPage } from '../CategoriesPage';
import { CategoryProvider } from '../../context/CategoryContext';
import { ToastProvider } from '../../components/ui/Toast';
import type { Category, CategoryGroup } from '../../types';

const api = vi.hoisted(() => ({
  getAll: vi.fn(), create: vi.fn(), update: vi.fn(), delete: vi.fn(),
  getGroups: vi.fn(), createGroup: vi.fn(), renameGroup: vi.fn(), deleteGroup: vi.fn(),
}));
vi.mock('../../api/categories', () => ({ categoriesApi: api }));

const group = (id: string, name: string): CategoryGroup => ({ id, name, sortOrder: 0, createdAt: '', updatedAt: '' });
const category = (name: string, type: Category['type'], groupId?: string): Category => ({
  id: name, name, type, groupId, color: '#000', icon: 'folder', sortOrder: 0, isArchived: false, createdAt: '', updatedAt: '',
});

let groups: CategoryGroup[];

async function renderPage() {
  render(<ToastProvider><CategoryProvider><CategoriesPage /></CategoryProvider></ToastProvider>);
  await screen.findByTestId('create-group-btn');
}

const headings = () => screen.queryAllByRole('heading', { level: 3 }).map((h) => h.textContent);
const textOrder = (...words: string[]) => {
  const text = document.body.textContent ?? '';
  const found = words.map((w) => text.indexOf(w));
  expect(found).not.toContain(-1);
  expect(found).toEqual([...found].sort((a, b) => a - b));
};

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  groups = [group('g1', 'Bills'), group('g2', 'Fun'), group('g3', 'Empty one')];
  api.getGroups.mockImplementation(() => Promise.resolve(groups));
  api.getAll.mockResolvedValue([
    category('Loose', 'expense'), category('Games', 'expense', 'g2'),
    category('Rent', 'expense', 'g1'), category('Salary', 'income'),
  ]);
});

describe('CategoriesPage groups', () => {
  it.each(['list', 'grid'])('shows group headings in order with Ungrouped last in %s view', async (view) => {
    await renderPage();
    await userEvent.click(screen.getByRole('button', { name: view === 'list' ? 'List view' : 'Grid view' }));
    expect(headings()).toEqual(['Bills', 'Fun', 'Empty one', 'Ungrouped']);
    textOrder('Income', 'Salary', 'Expense', 'Bills', 'Rent', 'Fun', 'Games', 'Empty one', 'Ungrouped', 'Loose');
  });

  it('shows no Ungrouped heading when there are no groups', async () => {
    groups = [];
    await renderPage();
    expect(headings()).toEqual([]);
    expect(screen.getByText('Loose')).toBeInTheDocument();
  });

  it('leaves out a group that holds only income', async () => {
    groups = [group('g0', 'Income'), ...groups];
    api.getAll.mockResolvedValue([category('Salary', 'income', 'g0'), category('Rent', 'expense', 'g1')]);
    await renderPage();
    expect(headings()).toEqual(['Bills', 'Fun', 'Empty one']);
    await userEvent.click(screen.getByTestId('create-category-btn'));
    expect(within(screen.getByTestId('cat-group-select')).queryByText('Income')).not.toBeInTheDocument();
  });

  it('adds a group and shows it although it is empty', async () => {
    api.createGroup.mockImplementation((name: string) => {
      groups = [...groups, group('g4', name)];
      return Promise.resolve(groups[3]);
    });
    await renderPage();

    await userEvent.click(screen.getByTestId('create-group-btn'));
    await userEvent.type(screen.getByTestId('group-name-input'), '  Pets ');
    await userEvent.click(screen.getByTestId('group-submit-btn'));

    expect(api.createGroup).toHaveBeenCalledExactlyOnceWith('Pets');
    expect(await screen.findByRole('heading', { name: 'Pets' })).toBeInTheDocument();
    expect(screen.queryByTestId('modal')).not.toBeInTheDocument();
  });

  it('renames a group and keeps the form open on an error', async () => {
    api.renameGroup.mockRejectedValueOnce('Validation error: A group named "Fun" already exists');
    api.renameGroup.mockImplementation((id: string, name: string) => {
      groups = groups.map((g) => (g.id === id ? { ...g, name } : g));
      return Promise.resolve(groups[0]);
    });
    await renderPage();

    await userEvent.click(screen.getByRole('button', { name: 'Rename group Bills' }));
    const input = screen.getByTestId('group-name-input');
    expect(input).toHaveValue('Bills');
    await userEvent.clear(input);
    await userEvent.type(input, 'Fun');
    await userEvent.click(screen.getByTestId('group-submit-btn'));
    expect(within(screen.getByTestId('modal')).getByText(/already exists/)).toBeInTheDocument();
    expect(input).toHaveValue('Fun');

    await userEvent.clear(input);
    await userEvent.type(input, 'Home');
    await userEvent.click(screen.getByTestId('group-submit-btn'));
    expect(api.renameGroup).toHaveBeenLastCalledWith('g1', 'Home');
    expect(await screen.findByRole('heading', { name: 'Home' })).toBeInTheDocument();
  });

  it('asks before deleting a group', async () => {
    api.deleteGroup.mockImplementation((id: string) => {
      groups = groups.filter((g) => g.id !== id);
      return Promise.resolve();
    });
    await renderPage();
    const trigger = screen.getByRole('button', { name: 'Delete group Bills' });

    await userEvent.click(trigger);
    expect(screen.getByTestId('confirm-dialog')).toHaveTextContent('Its categories are kept and move to Ungrouped.');
    await userEvent.click(screen.getByTestId('confirm-no'));
    expect(api.deleteGroup).not.toHaveBeenCalled();

    await userEvent.click(trigger);
    await userEvent.click(screen.getByTestId('confirm-yes'));
    expect(api.deleteGroup).toHaveBeenCalledExactlyOnceWith('g1');
    expect(headings()).toEqual(['Fun', 'Empty one', 'Ungrouped']);
    // Rent's group no longer exists, so it is listed with the ungrouped.
    textOrder('Ungrouped', 'Rent');
  });
});
