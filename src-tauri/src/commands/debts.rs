use chrono::{Months, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};
use tauri::State;
use uuid::Uuid;

use crate::db::DbState;
use crate::error::{AppError, AppResult};
use crate::helpers::timestamps::now_utc;
use crate::models::debt::{Debt, DebtInput, DebtSuggestion};

const KINDS: [&str; 6] = ["credit_card", "car_loan", "personal_loan", "student_loan", "mortgage", "other"];

#[tauri::command]
pub fn get_debts(month: String, state: State<DbState>) -> AppResult<Vec<Debt>> {
    let conn = state.read_conn.lock().unwrap();
    get_debts_inner(&conn, &month)
}

#[tauri::command]
pub fn get_debt_suggestions(month: String, state: State<DbState>) -> AppResult<Vec<DebtSuggestion>> {
    let conn = state.read_conn.lock().unwrap();
    get_debt_suggestions_inner(&conn, &month)
}

/// Creates a debt when `id` is None, otherwise replaces it.
#[tauri::command]
pub fn save_debt(id: Option<String>, input: DebtInput, state: State<DbState>) -> AppResult<String> {
    let conn = state.write_conn.lock().unwrap();
    save_debt_inner(&conn, id, input)
}

#[tauri::command]
pub fn delete_debt(id: String, state: State<DbState>) -> AppResult<()> {
    let conn = state.write_conn.lock().unwrap();
    if conn.execute("DELETE FROM debts WHERE id = ?1", [&id])? == 0 {
        return Err(AppError::NotFound(format!("debt {id}")));
    }
    Ok(())
}

/// Amount owed on an account: the app stores money owed as a negative balance.
fn account_owed(conn: &Connection, account_id: &str) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT -(a.opening_balance + COALESCE((
             SELECT SUM(CASE WHEN t.kind = 'expense' THEN -t.amount ELSE t.amount END)
             FROM transactions t WHERE t.account_id = a.id), 0))
         FROM accounts a WHERE a.id = ?1",
        [account_id],
        |r| r.get(0),
    )?)
}

fn get_debts_inner(conn: &Connection, month: &str) -> AppResult<Vec<Debt>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, kind, account_id, payee, balance, balance_date, apr_milli, min_payment,
                base_payment, monthly_charges, promo_apr_milli, promo_end_date
         FROM debts ORDER BY created_at, id",
    )?;
    let mut debts = stmt
        .query_map([], |r| {
            Ok(Debt {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                account_id: r.get(3)?,
                payee: r.get(4)?,
                balance: r.get(5)?,
                balance_date: r.get(6)?,
                apr_milli: r.get(7)?,
                min_payment: r.get(8)?,
                base_payment: r.get(9)?,
                monthly_charges: r.get(10)?,
                promo_apr_milli: r.get(11)?,
                promo_end_date: r.get(12)?,
                paid_this_month: 0,
                paid_in_balance: 0,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let in_month = format!("{month}-%");
    for debt in &mut debts {
        if let Some(account_id) = &debt.account_id {
            debt.balance = account_owed(conn, account_id)?;
            // Only transfers count: other money coming in may be a refund.
            debt.paid_this_month = conn.query_row(
                "SELECT COALESCE(SUM(amount), 0) FROM transactions
                 WHERE account_id = ?1 AND date LIKE ?2
                   AND kind = 'transfer' AND amount > 0",
                params![account_id, in_month],
                |r| r.get(0),
            )?;
            debt.paid_in_balance = debt.paid_this_month;
        } else if let (Some(payee), true) = (&debt.payee, debt.kind != "mortgage") {
            // Mortgage payments usually include escrow, so they can't be read as debt payments.
            (debt.paid_this_month, debt.paid_in_balance) = conn.query_row(
                "SELECT COALESCE(SUM(amount), 0),
                        COALESCE(SUM(CASE WHEN date <= ?3 THEN amount ELSE 0 END), 0)
                 FROM transactions
                 WHERE kind = 'expense' AND date LIKE ?2 AND LOWER(TRIM(payee)) = LOWER(TRIM(?1))",
                params![payee, in_month, debt.balance_date],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
        }
    }
    Ok(debts)
}

fn validate(input: &DebtInput) -> AppResult<()> {
    let fail = |msg: &str| Err(AppError::Validation(msg.to_string()));
    let valid_date = |d: &str| NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok();

    if input.name.trim().is_empty() {
        return fail("Name is required");
    }
    if !KINDS.contains(&input.kind.as_str()) {
        return fail("Unknown debt type");
    }
    if input.balance < 0 || input.min_payment < 0 || input.base_payment < 0 || input.monthly_charges < 0 {
        return fail("Amounts cannot be negative");
    }
    if !(0..=100_000).contains(&input.apr_milli)
        || !(0..=100_000).contains(&input.promo_apr_milli.unwrap_or(0))
    {
        return fail("APR must be between 0% and 100%");
    }
    if !valid_date(&input.balance_date) {
        return fail("Balance date is not valid");
    }
    match (&input.promo_apr_milli, &input.promo_end_date) {
        (None, None) => Ok(()),
        (Some(_), Some(end)) if valid_date(end) => Ok(()),
        _ => fail("A promotional APR needs both a rate and an end date"),
    }
}

fn save_debt_inner(conn: &Connection, id: Option<String>, input: DebtInput) -> AppResult<String> {
    validate(&input)?;
    let now = now_utc();
    let is_new = id.is_none();
    let id = id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let payee = input.payee.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    if let (Some(payee), None) = (&payee, &input.account_id) {
        let taken: Option<String> = conn.query_row(
            "SELECT name FROM debts WHERE LOWER(payee) = LOWER(?1) AND id != ?2 LIMIT 1",
            params![payee, id],
            |r| r.get(0),
        ).optional()?;
        if let Some(name) = taken {
            return Err(AppError::Validation(format!(
                "{name} already uses that payee, so one payment would count for both. Leave the payee empty for this debt."
            )));
        }
    }
    // Keep a copy of a linked account's balance in case the account is deleted later.
    let balance = match &input.account_id {
        Some(account_id) => account_owed(conn, account_id)?.max(0),
        None => input.balance,
    };

    let sql = if is_new {
        "INSERT INTO debts (id, name, kind, account_id, payee, balance, balance_date, apr_milli, min_payment,
             base_payment, monthly_charges, promo_apr_milli, promo_end_date, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)"
    } else {
        "UPDATE debts SET name=?2, kind=?3, account_id=?4, payee=?5, balance=?6, balance_date=?7, apr_milli=?8,
             min_payment=?9, base_payment=?10, monthly_charges=?11, promo_apr_milli=?12, promo_end_date=?13,
             updated_at=?14
         WHERE id=?1"
    };
    let rows = conn.execute(
        sql,
        params![
            id, input.name.trim(), input.kind, input.account_id, payee, balance, input.balance_date,
            input.apr_milli, input.min_payment, input.base_payment, input.monthly_charges,
            input.promo_apr_milli, input.promo_end_date, now
        ],
    ).map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            AppError::Validation("That account is already in your plan".to_string())
        } else {
            AppError::Db(e)
        }
    })?;
    if rows == 0 {
        return Err(AppError::NotFound(format!("debt {id}")));
    }
    Ok(id)
}

fn guess_kind(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    let has = |word: &str| lower.split(|c: char| !c.is_alphanumeric()).any(|w| w == word);
    if lower.contains("mortgage") {
        "mortgage"
    } else if has("student") {
        "student_loan"
    } else if has("car") || has("auto") {
        "car_loan"
    } else if has("loan") {
        "personal_loan"
    } else {
        "other"
    }
}

fn per_month(amount: i64, frequency: &str) -> i64 {
    match frequency {
        "daily" => amount * 365 / 12,
        "weekly" => amount * 52 / 12,
        "biweekly" => amount * 26 / 12,
        "quarterly" => amount / 3,
        "yearly" => amount / 12,
        _ => amount,
    }
}

fn get_debt_suggestions_inner(conn: &Connection, month: &str) -> AppResult<Vec<DebtSuggestion>> {
    let first = NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d")
        .map_err(|_| AppError::Validation(format!("Invalid month: {month}")))?;
    let three_months_ago = first
        .checked_sub_months(Months::new(3))
        .ok_or_else(|| AppError::Validation(format!("Invalid month: {month}")))?;

    // Credit cards, accounts a debt-marked transfer pays into, and "other" accounts that owe money.
    let mut stmt = conn.prepare(
        "SELECT a.id, a.name, a.type FROM accounts a
         WHERE a.is_archived = 0
           AND a.id NOT IN (SELECT account_id FROM debts WHERE account_id IS NOT NULL)
           AND (a.type IN ('credit_card', 'other')
                OR a.id IN (SELECT transfer_to_account_id FROM recurring_transactions
                            WHERE is_debt = 1 AND is_active = 1 AND kind = 'transfer'
                              AND transfer_to_account_id IS NOT NULL))
         ORDER BY a.sort_order, a.name",
    )?;
    let accounts = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut out = Vec::new();
    for (id, name, account_type) in accounts {
        let owed = account_owed(conn, &id)?;
        if account_type == "other" && owed <= 0 {
            continue;
        }
        // Interest is left out because the plan adds its own.
        let charges: i64 = conn.query_row(
            "SELECT COALESCE(SUM(amount), 0) / 3 FROM transactions
             WHERE account_id = ?1 AND kind = 'expense' AND date >= ?2 AND date < ?3
               AND payee NOT LIKE '%interest%' AND description NOT LIKE '%interest%'",
            params![id, three_months_ago.to_string(), first.to_string()],
            |r| r.get(0),
        )?;
        let is_card = account_type == "credit_card";
        out.push(DebtSuggestion {
            kind: if is_card { "credit_card" } else { guess_kind(&name) }.to_string(),
            name,
            account_id: Some(id),
            payee: None,
            balance: owed.max(0),
            payment: 0,
            monthly_charges: if is_card { charges } else { 0 },
        });
    }

    // Recurring bills marked as debt, then payees of transactions tagged "Debt" (newest first).
    let mut stmt = conn.prepare(
        "SELECT TRIM(payee), amount, frequency FROM (
             SELECT payee, amount, frequency, 0 AS source, next_date AS date
             FROM recurring_transactions
             WHERE is_debt = 1 AND is_active = 1 AND kind = 'expense'
             UNION ALL
             SELECT t.payee, t.amount, 'monthly', 1, t.date
             FROM transactions t
             JOIN transaction_tags tt ON tt.transaction_id = t.id
             JOIN tags g ON g.id = tt.tag_id
             WHERE LOWER(g.name) = 'debt' AND t.kind = 'expense')
         WHERE TRIM(payee) != ''
           AND LOWER(TRIM(payee)) NOT IN (SELECT LOWER(payee) FROM debts WHERE payee IS NOT NULL)
         ORDER BY source, date DESC",
    )?;
    let bills = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut seen = std::collections::HashSet::new();
    for (payee, amount, frequency) in bills {
        if seen.insert(payee.to_lowercase()) {
            out.push(DebtSuggestion {
                kind: guess_kind(&payee).to_string(),
                name: payee.clone(),
                account_id: None,
                payee: Some(payee),
                balance: 0,
                payment: per_month(amount, &frequency),
                monthly_charges: 0,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::run_migrations;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO accounts (id, name, type, currency_code, opening_balance, sort_order, created_at, updated_at) VALUES
                ('chk', 'Checking', 'checking', 'USD', 500000, 0, '', ''),
                ('visa', 'Visa', 'credit_card', 'USD', -100000, 1, '', '');",
        ).unwrap();
        conn
    }

    fn tx(conn: &Connection, id: &str, account: &str, date: &str, amount: i64, kind: &str, payee: &str) {
        conn.execute(
            "INSERT INTO transactions (id, account_id, date, amount, kind, payee, description, is_cleared, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '', 0, '', '')",
            params![id, account, date, amount, kind, payee],
        ).unwrap();
    }

    fn input(name: &str, kind: &str) -> DebtInput {
        DebtInput {
            name: name.into(),
            kind: kind.into(),
            account_id: None,
            payee: None,
            balance: 1_000_000,
            balance_date: "2027-01-10".into(),
            apr_milli: 6_125,
            min_payment: 30_000,
            base_payment: 30_000,
            monthly_charges: 0,
            promo_apr_milli: None,
            promo_end_date: None,
        }
    }

    #[test]
    fn linked_card_uses_live_balance_and_payments() {
        let conn = setup();
        let card = DebtInput { account_id: Some("visa".into()), ..input("Visa", "credit_card") };
        save_debt_inner(&conn, None, card.clone()).unwrap();
        tx(&conn, "a", "visa", "2027-01-03", 5_000, "expense", "Shop");
        tx(&conn, "b", "visa", "2027-01-05", 20_000, "transfer", "Transfer from account");
        tx(&conn, "c", "visa", "2026-12-05", 1_000, "income", "Payment");
        tx(&conn, "d", "visa", "2027-01-06", 700, "income", "Shop refund");

        let debt = &get_debts_inner(&conn, "2027-01").unwrap()[0];
        assert_eq!(debt.balance, 100_000 + 5_000 - 20_000 - 1_000 - 700);
        assert_eq!((debt.paid_this_month, debt.paid_in_balance), (20_000, 20_000));

        // The same account can't be added twice.
        assert!(save_debt_inner(&conn, None, card).is_err());
    }

    #[test]
    fn payee_payments_split_on_balance_date() {
        let conn = setup();
        let loan = DebtInput { payee: Some(" Auto Loan ".into()), ..input("Car", "car_loan") };
        save_debt_inner(&conn, None, loan).unwrap();
        tx(&conn, "a", "chk", "2027-01-05", 30_000, "expense", "AUTO LOAN");
        tx(&conn, "b", "chk", "2027-01-20", 10_000, "expense", "Auto Loan");

        let debt = &get_debts_inner(&conn, "2027-01").unwrap()[0];
        assert_eq!(debt.balance, 1_000_000);
        assert_eq!((debt.paid_this_month, debt.paid_in_balance), (40_000, 30_000));
    }

    #[test]
    fn suggests_cards_marked_bills_and_tagged_payees_once() {
        let conn = setup();
        conn.execute_batch(
            "INSERT INTO recurring_transactions (id, account_id, payee, amount, kind, frequency, start_date, next_date, is_debt, created_at, updated_at) VALUES
                ('r1', 'chk', 'Auto Loan', 30000, 'expense', 'monthly', '2027-01-01', '2027-01-01', 1, '', ''),
                ('r2', 'chk', 'Netflix', 1500, 'expense', 'monthly', '2027-01-01', '2027-01-01', 0, '', '');",
        ).unwrap();
        tx(&conn, "a", "chk", "2026-12-01", 29_000, "expense", "auto loan");
        tx(&conn, "b", "chk", "2026-12-02", 150_000, "expense", "Home Mortgage Co");
        tx(&conn, "c", "visa", "2026-12-03", 9_000, "expense", "Groceries");
        tx(&conn, "d", "visa", "2026-12-04", 3_000, "expense", "Interest charge");
        conn.execute_batch(
            "INSERT INTO transaction_tags (transaction_id, tag_id, created_at)
             SELECT t.id, g.id, '' FROM transactions t, tags g WHERE t.id IN ('a', 'b') AND g.name = 'Debt';",
        ).unwrap();

        let found = get_debt_suggestions_inner(&conn, "2027-01").unwrap();
        let summary: Vec<_> = found.iter().map(|s| (s.name.as_str(), s.kind.as_str(), s.payment)).collect();
        assert_eq!(summary, [
            ("Visa", "credit_card", 0),
            ("Auto Loan", "car_loan", 30_000),
            ("Home Mortgage Co", "mortgage", 150_000),
        ]);
        assert_eq!(found[0].monthly_charges, 3_000);

        let loan = DebtInput { payee: Some("Auto Loan".into()), ..input("Car", "car_loan") };
        save_debt_inner(&conn, None, loan).unwrap();
        let left = get_debt_suggestions_inner(&conn, "2027-01").unwrap();
        assert!(left.iter().all(|s| s.name != "Auto Loan"));
    }

    #[test]
    fn deleting_a_linked_account_keeps_the_debt() {
        let conn = setup();
        save_debt_inner(&conn, None, DebtInput { account_id: Some("visa".into()), ..input("Visa", "credit_card") }).unwrap();
        conn.execute("DELETE FROM accounts WHERE id = 'visa'", []).unwrap();
        let debt = &get_debts_inner(&conn, "2027-01").unwrap()[0];
        assert_eq!((debt.account_id.as_deref(), debt.balance), (None, 100_000));
    }

    #[test]
    fn rerunning_migrations_keeps_debts_and_a_deleted_tag_deleted() {
        let conn = setup();
        save_debt_inner(&conn, None, input("Loan", "personal_loan")).unwrap();
        conn.execute("DELETE FROM tags WHERE name = 'Debt'", []).unwrap();
        run_migrations(&conn).unwrap();
        assert_eq!(get_debts_inner(&conn, "2027-01").unwrap().len(), 1);
        let tags: i64 = conn.query_row("SELECT COUNT(*) FROM tags", [], |r| r.get(0)).unwrap();
        assert_eq!(tags, 0);
    }

    #[test]
    fn two_debts_cannot_share_a_payee() {
        let conn = setup();
        let loan = |name: &str| DebtInput { payee: Some("Nelnet".into()), ..input(name, "student_loan") };
        let first = save_debt_inner(&conn, None, loan("Loan A")).unwrap();
        assert!(save_debt_inner(&conn, None, DebtInput { payee: Some(" nelnet ".into()), ..loan("Loan B") }).is_err());
        save_debt_inner(&conn, Some(first), loan("Loan A renamed")).unwrap();
        save_debt_inner(&conn, None, DebtInput { payee: None, ..loan("Loan B") }).unwrap();
    }

    #[test]
    fn rejects_bad_input() {
        let conn = setup();
        for bad in [
            DebtInput { name: " ".into(), ..input("x", "other") },
            input("x", "yacht"),
            DebtInput { apr_milli: 100_001, ..input("x", "other") },
            DebtInput { min_payment: -1, ..input("x", "other") },
            DebtInput { promo_apr_milli: Some(0), ..input("x", "other") },
        ] {
            assert!(save_debt_inner(&conn, None, bad).is_err());
        }
        assert!(save_debt_inner(&conn, Some("missing".into()), input("x", "other")).is_err());
    }
}
