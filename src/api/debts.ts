import { invoke } from './invoke';
import { Debt, DebtInput, DebtSuggestion } from '../types';

/** `month` is the current month as YYYY-MM. */
export const debtsApi = {
  getAll: (month: string) => invoke<Debt[]>('get_debts', { month }, []),
  getSuggestions: (month: string) => invoke<DebtSuggestion[]>('get_debt_suggestions', { month }, []),
  save: (id: string | null, input: DebtInput) => invoke<string>('save_debt', { id, input }),
  delete: (id: string) => invoke<void>('delete_debt', { id }),
};
