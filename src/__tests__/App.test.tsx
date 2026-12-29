import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import App from '../App';
import { useApp } from '../context/AppContext';

const mocks = vi.hoisted(() => ({
  autoPost: vi.fn(),
  checkDue: vi.fn(),
  generateAll: vi.fn(),
  dashboardMounts: vi.fn(),
  transactionMounts: vi.fn(),
}));

vi.mock('../api/recurring', () => ({
  recurringApi: { autoPost: mocks.autoPost, checkDue: mocks.checkDue, generateAll: mocks.generateAll },
}));
vi.mock('../api/encryption', () => ({
  encryptionApi: { checkStatus: () => Promise.resolve({ isEncrypted: false }) },
}));
vi.mock('../api/settings', () => ({
  settingsApi: { get: () => Promise.resolve('true'), set: () => Promise.resolve() },
}));
vi.mock('../api/accounts', () => ({ accountsApi: { getAll: () => Promise.resolve([]) } }));
vi.mock('../api/categories', () => ({ categoriesApi: { getAll: () => Promise.resolve([]), getGroups: () => Promise.resolve([]) } }));

vi.mock('../components/layout/MainLayout', () => ({
  MainLayout: ({ children }: { children: React.ReactNode }) => {
    const { navigate, setActiveAccountId } = useApp();
    return (
      <div>
        <button onClick={() => navigate('dashboard')}>go dashboard</button>
        <button onClick={() => navigate('categories')}>go categories</button>
        <button onClick={() => navigate('transactions')}>go transactions</button>
        <button onClick={() => navigate('rules')}>go broken</button>
        <button onClick={() => setActiveAccountId('a1')}>filter account</button>
        {children}
      </div>
    );
  },
}));
vi.mock('../views/DashboardPage', async () => {
  const { useEffect } = await import('react');
  return {
    DashboardPage: () => {
      useEffect(() => { mocks.dashboardMounts(); }, []);
      return <p>dashboard page</p>;
    },
  };
});
vi.mock('../views/TransactionsPage', async () => {
  const { useEffect } = await import('react');
  return {
    TransactionsPage: () => {
      useEffect(() => { mocks.transactionMounts(); }, []);
      return <p>transactions page</p>;
    },
  };
});
vi.mock('../views/CategoriesPage', () => ({ CategoriesPage: () => <p>categories page</p> }));
vi.mock('../views/RulesPage', () => ({
  RulesPage: () => { throw new Error('boom'); },
}));

describe('App', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.autoPost.mockResolvedValue({ generatedCount: 0, itemsProcessed: 0 });
    mocks.checkDue.mockResolvedValue([]);
  });

  it('keeps other pages working after one page crashes, and retries it on return', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    render(<App />);
    await screen.findByText('dashboard page');

    fireEvent.click(screen.getByText('go broken'));
    expect(screen.getByText('Something went wrong')).toBeInTheDocument();

    fireEvent.click(screen.getByText('go categories'));
    expect(screen.getByText('categories page')).toBeInTheDocument();
    expect(screen.queryByText('Something went wrong')).not.toBeInTheDocument();

    fireEvent.click(screen.getByText('go broken'));
    expect(screen.getByText('Something went wrong')).toBeInTheDocument();
    vi.mocked(console.error).mockRestore();
  });

  it('does not remount Transactions when its account filter changes', async () => {
    render(<App />);
    await screen.findByText('dashboard page');
    fireEvent.click(screen.getByText('go transactions'));
    fireEvent.click(screen.getByText('filter account'));
    expect(mocks.transactionMounts).toHaveBeenCalledTimes(1);
  });

  it('shows a toast when the due-items check fails', async () => {
    mocks.checkDue.mockRejectedValue('db locked');
    render(<App />);
    expect(await screen.findByText('Failed to check recurring transactions: db locked')).toBeInTheDocument();
  });

  it('reloads the Dashboard after recurring items are generated', async () => {
    mocks.checkDue.mockResolvedValue([
      { recurring: { id: 'r1', payee: 'Rent', kind: 'expense', amount: 100 }, missedCount: 1 },
    ]);
    mocks.generateAll.mockResolvedValue(1);
    render(<App />);
    fireEvent.click(await screen.findByTestId('recurring-generate-btn'));
    await vi.waitFor(() => expect(mocks.dashboardMounts).toHaveBeenCalledTimes(2));
  });

  it('posts auto-post items before asking about the rest, and reloads the Dashboard', async () => {
    mocks.autoPost.mockResolvedValue({ generatedCount: 2, itemsProcessed: 1 });
    render(<App />);
    await vi.waitFor(() => expect(mocks.dashboardMounts).toHaveBeenCalledTimes(2));
    await vi.waitFor(() => expect(mocks.checkDue).toHaveBeenCalledTimes(1));
    expect(mocks.autoPost.mock.invocationCallOrder[0]).toBeLessThan(mocks.checkDue.mock.invocationCallOrder[0]);
    expect(screen.queryByTestId('recurring-generate-btn')).not.toBeInTheDocument();
  });
});
