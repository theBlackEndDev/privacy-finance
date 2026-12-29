import { useState, useEffect } from 'react';
import { Account } from '../types';
import { accountsApi } from '../api/accounts';
import { ReconciliationWizard } from '../components/reconciliation/ReconciliationWizard';
import { Tooltip } from '../components/ui/Tooltip';
import { EmptyState } from '../components/ui/EmptyState';
import { ACCOUNT_TYPE_LABELS } from '../utils/accountTypes';
import { useToast } from '../components/ui/Toast';
import styles from './ReconciliationPage.module.css';

export function ReconciliationPage() {
  const [accounts, setAccounts] = useState<Account[] | null>(null);
  const [selectedAccount, setSelectedAccount] = useState<Account | null>(null);
  const toast = useToast();

  useEffect(() => {
    accountsApi.getAll().then(setAccounts).catch((err) => toast(String(err), 'error'));
  }, []);

  const openAccounts = accounts?.filter((a) => !a.isArchived);

  if (selectedAccount) {
    return (
      <div className={styles.page}>
        <h2 className={styles.title}>Reconcile: {selectedAccount.name}</h2>
        <ReconciliationWizard
          accountId={selectedAccount.id}
          accountName={selectedAccount.name}
          onClose={() => setSelectedAccount(null)}
        />
      </div>
    );
  }

  return (
    <div className={styles.page}>
      <h2 className={styles.title}>Account Reconciliation</h2>
      <p className={styles.subtitle}>
        Select an account to reconcile against your bank statement.{' '}
        <Tooltip text="Reconciliation verifies your records match your bank's. Compare your statement balance, mark matching transactions, and catch any discrepancies." />
      </p>
      {openAccounts?.length === 0 ? (
        <EmptyState
          title="No accounts to reconcile"
          description="Add an account on the Accounts page, then come back to reconcile it."
        />
      ) : (
        <div className={styles.accountList} data-testid="recon-account-select">
          {openAccounts?.map((account) => (
            <button
              key={account.id}
              className={styles.accountCard}
              onClick={() => setSelectedAccount(account)}
              data-testid={`recon-account-${account.id}`}
            >
              <span className={styles.accountName}>{account.name}</span>
              <span className={styles.accountType}>{ACCOUNT_TYPE_LABELS[account.type] ?? account.type}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
