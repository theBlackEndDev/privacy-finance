// ── Accounts ──────────────────────────────────────────────────────

export interface Account {
  id: string;
  name: string;
  type: 'checking' | 'savings' | 'credit_card' | 'cash' | 'investment' | 'other';
  currencyCode: string;
  openingBalance: number; // cents
  sortOrder: number;
  isArchived: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface CreateAccountInput {
  name: string;
  type: Account['type'];
  currencyCode?: string;
  openingBalance?: number;
  sortOrder?: number;
}

export interface UpdateAccountInput {
  name?: string;
  type?: Account['type'];
  currencyCode?: string;
  openingBalance?: number;
  sortOrder?: number;
  isArchived?: boolean;
}

// ── Categories ────────────────────────────────────────────────────

export interface Category {
  id: string;
  name: string;
  color: string;
  icon: string;
  type: 'income' | 'expense';
  sortOrder: number;
  isArchived: boolean;
  groupId?: string;
  groupName?: string;
  createdAt: string;
  updatedAt: string;
}

export interface CategoryGroup {
  id: string;
  name: string;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
}

export interface CreateCategoryInput {
  name: string;
  type: Category['type'];
  color?: string;
  icon?: string;
  sortOrder?: number;
  groupId?: string | null;
  newGroupName?: string;
}

export interface UpdateCategoryInput {
  name?: string;
  type?: Category['type'];
  color?: string;
  icon?: string;
  sortOrder?: number;
  isArchived?: boolean;
  groupId?: string | null;
  newGroupName?: string;
}

// ── Transactions ──────────────────────────────────────────────────

export interface Transaction {
  id: string;
  accountId: string;
  date: string;           // YYYY-MM-DD
  amount: number;         // cents, always positive
  kind: 'income' | 'expense' | 'transfer';
  categoryId: string | null;
  categoryName: string | null;
  categoryColor: string | null;
  payee: string;
  description: string;
  isCleared: boolean;
  isSplit: boolean;
  transferGroupId: string | null;
  importBatchId: string | null;
  createdAt: string;
  updatedAt: string;
  tags: TagBrief[];
}

export interface CreateTransactionInput {
  accountId: string;
  date: string;
  amount: number;
  kind: Transaction['kind'];
  categoryId?: string | null;
  payee?: string;
  description?: string;
  isCleared?: boolean;
}

export interface UpdateTransactionInput {
  date?: string;
  amount?: number;
  kind?: Transaction['kind'];
  categoryId?: string | null;
  payee?: string;
  description?: string;
  isCleared?: boolean;
}

export interface TransactionFilters {
  accountId?: string;
  kind?: string;
  categoryId?: string;
  tagId?: string;
  search?: string;
  dateFrom?: string;
  dateTo?: string;
  page?: number;
  pageSize?: number;
}

export interface TransactionPage {
  items: Transaction[];
  total: number;
  page: number;
  pageSize: number;
}

export interface CreateTransferInput {
  fromAccountId: string;
  toAccountId: string;
  amount: number;
  date: string;
  description?: string;
}

// ── Dashboard ─────────────────────────────────────────────────────

export interface CategorySummary {
  categoryId: string | null;
  categoryName: string;
  categoryColor: string;
  total: number; // cents (negative for expenses)
}

export interface MonthSummary {
  month: string; // YYYY-MM
  income: number;
  expense: number;
  net: number;
}

export interface AccountBalance {
  accountId: string;
  accountName: string;
  accountType: string;
  balance: number; // cents
  isArchived: boolean;
}

export interface DashboardData {
  income: number;
  expense: number;
  net: number;
  byCategory: CategorySummary[];
}

// ── Import ────────────────────────────────────────────────────────

export interface CsvPreview {
  headers: string[];
  rows: string[][];
  delimiter: string;
}

export interface ColumnMapping {
  csvColumn: string;
  field: string; // 'date' | 'payee' | 'description' | 'amount' | 'debit' | 'credit'
}

export interface ImportInput {
  filePath: string;
  accountId: string;
  mappings: ColumnMapping[];
  dateFormat: string;
  amountFormat: string; // 'single' | 'single_flipped' | 'debit_credit'
  profileId?: string | null;
}

export interface ImportRowError {
  row: number;
  message: string;
}

export interface ImportResult {
  batchId: string;
  imported: number;
  /** Rows that are a recurring bill's payment, so they weren't added twice. */
  matched: number;
  duplicates: number;
  errors: ImportRowError[];
}

export interface ImportProfile {
  id: string;
  name: string;
  mapping: string; // JSON: { mappings, dateFormat, amountFormat }, or only the mappings array in old profiles
  createdAt: string;
}

// ── Recurring Transactions ────────────────────────────────────────

export type Frequency = 'daily' | 'weekly' | 'biweekly' | 'monthly' | 'quarterly' | 'yearly';

export interface RecurringTransaction {
  id: string;
  accountId: string;
  payee: string;
  description: string;
  amount: number;
  kind: 'income' | 'expense' | 'transfer';
  categoryId: string | null;
  transferToAccountId: string | null;
  frequency: Frequency;
  startDate: string;
  endDate: string | null;
  nextDate: string;
  isActive: boolean;
  autoPost: boolean;
  isDebt: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface CreateRecurringInput {
  accountId: string;
  payee?: string;
  description?: string;
  amount: number;
  kind: 'income' | 'expense' | 'transfer';
  categoryId?: string | null;
  transferToAccountId?: string | null;
  frequency: Frequency;
  startDate: string;
  endDate?: string | null;
  autoPost?: boolean;
  isDebt?: boolean;
}

export interface UpdateRecurringInput {
  accountId?: string;
  payee?: string;
  description?: string;
  amount?: number;
  kind?: string;
  categoryId?: string | null;
  transferToAccountId?: string | null;
  frequency?: string;
  startDate?: string;
  endDate?: string | null;
  nextDate?: string;
  isActive?: boolean;
  autoPost?: boolean;
  isDebt?: boolean;
}

export interface DueRecurringItem {
  recurring: RecurringTransaction;
  missedCount: number;
}

export interface GenerateResult {
  generatedCount: number;
  itemsProcessed: number;
}

// ── Debt Payoff ──────────────────────────────────────────────────

export type DebtKind = 'credit_card' | 'car_loan' | 'personal_loan' | 'student_loan' | 'mortgage' | 'other';

/** Rates are thousandths of a percent (22.99% = 22990). Amounts are cents. */
export interface DebtInput {
  name: string;
  kind: DebtKind;
  accountId: string | null;
  payee: string | null;
  balance: number;
  balanceDate: string;
  aprMilli: number;
  minPayment: number;
  /** What this debt adds to the fixed monthly total, kept after it is paid off. */
  basePayment: number;
  monthlyCharges: number;
  promoAprMilli: number | null;
  promoEndDate: string | null;
}

export interface Debt extends DebtInput {
  id: string;
  paidThisMonth: number;
  /** The part of paidThisMonth that balance already includes. */
  paidInBalance: number;
}

export interface DebtSuggestion {
  name: string;
  kind: DebtKind;
  accountId: string | null;
  payee: string | null;
  balance: number;
  payment: number;
  monthlyCharges: number;
}

// ── Search ────────────────────────────────────────────────────────

export interface SearchResult extends Transaction {
  snippet: string;
}

// ── Export + Backup ──────────────────────────────────────────────

export type ExportFormat = 'csv' | 'json' | 'full-json';

export interface ExportFilters {
  dateFrom?: string;
  dateTo?: string;
  accountId?: string;
}

export interface BackupInfo {
  fileSizeBytes: number;
  accountCount: number;
  categoryCount: number;
  transactionCount: number;
  recurringCount: number;
  dateRangeFrom: string | null;
  dateRangeTo: string | null;
}

// ── Budgeting ────────────────────────────────────────────────────

export interface Budget {
  id: string;
  year: number;
  month: number;
  notes: string;
  createdAt: string;
  updatedAt: string;
}

export interface BudgetCategoryRow {
  itemId: string;
  categoryId: string;
  categoryName: string;
  categoryColor: string;
  budgeted: number;  // cents
  spent: number;     // cents
  available: number; // cents (budgeted + rolloverAmount - spent)
  rollover: boolean;
  rolloverAmount: number; // cents carried in from the previous month
  groupId?: string;
  groupName?: string;
  targetAmount?: number | null;
}

export interface BudgetWithItems {
  budget: Budget;
  items: BudgetCategoryRow[];
}

export interface BudgetSummary {
  totalBudgeted: number;
  totalSpent: number;
  totalAvailable: number;
  totalIncome: number;
  toBeBudgeted: number;
}

export interface UpdateBudgetItemInput {
  budgeted?: number;
  rollover?: boolean;
  targetAmount?: number | null;
}

// ── Categorization Rules ──────────────────────────────────────────

export type MatchField = 'payee' | 'description' | 'amount';
export type MatchType = 'contains' | 'starts_with' | 'ends_with' | 'exact' | 'regex';

export interface CategorizationRule {
  id: string;
  name: string;
  matchField: MatchField;
  matchType: MatchType;
  pattern: string;
  categoryId: string;
  priority: number;
  isActive: boolean;
  applyCount: number;
  createdAt: string;
  updatedAt: string;
}

export interface CreateRuleInput {
  name: string;
  matchField: MatchField;
  matchType: MatchType;
  pattern: string;
  categoryId: string;
}

export interface UpdateRuleInput {
  name?: string;
  matchField?: MatchField;
  matchType?: MatchType;
  pattern?: string;
  categoryId?: string;
  isActive?: boolean;
}

export interface RuleTestResult {
  transactionId: string;
  date: string;
  payee: string;
  description: string;
  amount: number;
  matchedFieldValue: string;
}

// ── Splits ────────────────────────────────────────────────────────

export interface TransactionSplit {
  id: string;
  transactionId: string;
  categoryId: string;
  categoryName: string | null;
  categoryColor: string | null;
  amount: number;
  description: string;
  createdAt: string;
}

export interface CreateSplitInput {
  categoryId: string;
  amount: number;
  description: string;
}

// ── Tags ──────────────────────────────────────────────────────────

export interface Tag {
  id: string;
  name: string;
  color: string | null;
  createdAt: string;
}

export interface CreateTagInput {
  name: string;
  color?: string | null;
}

export interface TagBrief {
  id: string;
  name: string;
  color: string | null;
}

// ── Reports (Phase 17) ──────────────────────────────────────────

export interface ReportDateRange {
  startDate: string;
  endDate: string;
}

export interface IncomeExpenseMonth {
  month: string;
  income: number;
  expense: number;
  net: number;
}

export interface IncomeExpenseReport {
  months: IncomeExpenseMonth[];
  previousIncome: number;
  previousExpense: number;
}

export interface CategorySpendingRow {
  categoryId: string | null;
  categoryName: string;
  categoryColor: string;
  total: number;
  percentage: number;
}

export interface CashFlowPoint {
  date: string;
  income: number;
  expense: number;
  net: number;
  cumulative: number;
}

export interface NetWorthAccount {
  accountId: string;
  accountName: string;
  balance: number;
}

export interface NetWorthPoint {
  month: string;
  total: number;
  accounts: NetWorthAccount[];
}

export interface TagSpendingRow {
  tagId: string;
  tagName: string;
  tagColor: string | null;
  total: number;
}

export interface PayeeSpendingRow {
  payee: string;
  total: number;
  count: number;
}

// ── Reconciliation (Phase 18) ────────────────────────────────────

export interface Reconciliation {
  id: string;
  accountId: string;
  statementDate: string;
  statementBalance: number;
  status: 'pending' | 'completed' | 'cancelled';
  createdAt: string;
}

export interface ReconciliationItemDetail {
  transactionId: string;
  date: string;
  payee: string;
  amount: number;
  kind: string;
  isReconciled: boolean;
}

export interface ReconciliationSummary {
  reconciliation: Reconciliation;
  items: ReconciliationItemDetail[];
  clearedBalance: number;
  statementBalance: number;
  difference: number;
}

export interface StartReconciliationInput {
  accountId: string;
  statementDate: string;
  statementBalance: number;
}

export interface ExchangeRate {
  id: string;
  fromCurrency: string;
  toCurrency: string;
  rate: number;
  date: string;
  createdAt: string;
}

export interface CreateExchangeRateInput {
  fromCurrency: string;
  toCurrency: string;
  rate: number;
  date: string;
}

// ── Encryption ───────────────────────────────────────────────────

export interface EncryptionStatus {
  isEncrypted: boolean;
}

// ── AI Search ─────────────────────────────────────────────────────

export type SearchIntent = 'SPENDING_TOTAL' | 'SPENDING_BY_CATEGORY' | 'SPENDING_COMPARISON' | 'INCOME_TOTAL' | 'BALANCE_CHECK' | 'BUDGET_STATUS' | 'TRANSACTION_SEARCH' | 'TOP_MERCHANTS' | 'TOP_EXPENSES' | 'RECURRING_CHECK' | 'NET_WORTH' | 'CATEGORY_DETAIL';
export type CardType = 'total' | 'comparison' | 'budgetStatus' | 'transactionList' | 'breakdown' | 'accountSummary';

export interface TotalCardData { type: 'total'; label: string; amount: number; count: number; periodLabel: string; comparisonAmount?: number; comparisonCount?: number; changePct?: number; topItems: BreakdownItem[]; }
export interface ComparisonCardData { type: 'comparison'; label: string; currentLabel: string; currentAmount: number; previousLabel: string; previousAmount: number; changeAmount: number; changePct: number; }
export interface BudgetStatusCardData { type: 'budgetStatus'; items: BudgetStatusItem[]; periodLabel: string; }
/** `spent` and `received` cover every match, not only the listed rows. */
export interface TransactionListCardData { type: 'transactionList'; transactions: TransactionListItem[]; total: number; spent: number; received: number; count: number; label: string; }
export interface BreakdownCardData { type: 'breakdown'; label: string; items: BreakdownItem[]; total: number; }
export interface AccountSummaryCardData { type: 'accountSummary'; accounts: AccountSummaryItem[]; netWorth: number; }

export type CardData = TotalCardData | ComparisonCardData | BudgetStatusCardData | TransactionListCardData | BreakdownCardData | AccountSummaryCardData;

export interface BreakdownItem { name: string; color?: string; amount: number; percentage: number; }
export interface BudgetStatusItem { categoryName: string; color: string; budgeted: number; spent: number; available: number; }
export interface TransactionListItem { id: string; date: string; payee: string; amount: number; kind: string; categoryName?: string; }
export interface AccountSummaryItem { name: string; accountType: string; balance: number; }

export type AnswerSource = 'template' | 'modelRouter' | 'none';

export interface DatePeriod { startDate: string; endDate: string; label: string; }
export interface ExtractedEntities {
  categoryId: string | null;
  categoryName: string | null;
  accountId: string | null;
  accountName: string | null;
  datePeriod: DatePeriod | null;
  comparisonPeriod: DatePeriod | null;
  amountThreshold: number | null;
  amountOperator: string | null;
  merchant: string | null;
  wantsPercentage: boolean;
}
export interface IntentMatch { intent: SearchIntent; confidence: number; entities: ExtractedEntities; }
export interface RouterProposal { interpretation: string; intentMatch: IntentMatch; }

export interface AISearchResult {
  matched: boolean;
  intent: SearchIntent | null;
  cardType: CardType | null;
  cardData: CardData | null;
  textAnswer: string | null;
  source: AnswerSource;
  interpretation: string | null;
  proposal: RouterProposal | null;
  suggestions: string[];
  queryTimeMs: number;
}

// ── Views ─────────────────────────────────────────────────────────

export type View = 'dashboard' | 'accounts' | 'account-detail' | 'transactions' | 'categories' | 'import' | 'recurring' | 'budgets' | 'debts' | 'rules' | 'reports' | 'reconciliation';
