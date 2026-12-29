use tauri::State;
use uuid::Uuid;
use chrono::{Datelike, NaiveDate};
use crate::db::DbState;
use crate::error::{AppError, AppResult};
use crate::helpers::timestamps::now_utc;
use crate::models::recurring::{
    RecurringTransaction, CreateRecurringInput, UpdateRecurringInput,
    DueRecurringItem, GenerateResult,
};

fn row_to_recurring(row: &rusqlite::Row) -> rusqlite::Result<RecurringTransaction> {
    Ok(RecurringTransaction {
        id: row.get(0)?,
        account_id: row.get(1)?,
        payee: row.get(2)?,
        description: row.get(3)?,
        amount: row.get(4)?,
        kind: row.get(5)?,
        category_id: row.get(6)?,
        transfer_to_account_id: row.get(7)?,
        frequency: row.get(8)?,
        start_date: row.get(9)?,
        end_date: row.get(10)?,
        next_date: row.get(11)?,
        is_active: row.get::<_, i64>(12)? != 0,
        auto_post: row.get::<_, i64>(13)? != 0,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
        is_debt: row.get::<_, i64>(16)? != 0,
    })
}

const SELECT_COLS: &str =
    "id, account_id, payee, description, amount, kind, category_id, \
     transfer_to_account_id, frequency, start_date, end_date, next_date, \
     is_active, auto_post, created_at, updated_at, is_debt";

#[tauri::command]
pub fn get_all_recurring(state: State<DbState>) -> AppResult<Vec<RecurringTransaction>> {
    let conn = state.read_conn.lock().unwrap();
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_COLS} FROM recurring_transactions ORDER BY next_date ASC"
    ))?;
    let items = stmt.query_map([], |row| row_to_recurring(row))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(items)
}

#[tauri::command]
pub fn create_recurring(input: CreateRecurringInput, state: State<DbState>) -> AppResult<RecurringTransaction> {
    let conn = state.write_conn.lock().unwrap();
    create_recurring_inner(&conn, input)
}

pub(crate) fn create_recurring_inner(conn: &rusqlite::Connection, input: CreateRecurringInput) -> AppResult<RecurringTransaction> {
    let id = Uuid::new_v4().to_string();
    let now = now_utc();
    let payee = input.payee.unwrap_or_default();
    let description = input.description.unwrap_or_default();
    let auto_post = input.auto_post.unwrap_or(false);
    let is_debt = input.is_debt.unwrap_or(false);

    validate_amount(input.amount)?;
    validate_frequency(&input.frequency)?;
    validate_transfer_target(&input.kind, &input.account_id, input.transfer_to_account_id.as_deref())?;
    validate_date(&input.start_date, "start_date")?;
    if let Some(ref ed) = input.end_date {
        validate_date(ed, "end_date")?;
    }

    let transfer_to = input.transfer_to_account_id.filter(|_| input.kind == "transfer");

    // next_date starts at start_date
    let next_date = &input.start_date;

    conn.execute(
        "INSERT INTO recurring_transactions
         (id, account_id, payee, description, amount, kind, category_id,
          transfer_to_account_id, frequency, start_date, end_date, next_date,
          is_active, auto_post, created_at, updated_at, is_debt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1, ?13, ?14, ?15, ?16)",
        rusqlite::params![
            id, input.account_id, payee, description, input.amount, input.kind,
            input.category_id, transfer_to, input.frequency,
            input.start_date, input.end_date, next_date,
            auto_post as i64, now, now, is_debt as i64,
        ],
    )?;

    Ok(RecurringTransaction {
        id,
        account_id: input.account_id,
        payee,
        description,
        amount: input.amount,
        kind: input.kind,
        category_id: input.category_id,
        transfer_to_account_id: transfer_to,
        frequency: input.frequency,
        start_date: input.start_date.clone(),
        end_date: input.end_date,
        next_date: input.start_date,
        is_active: true,
        auto_post,
        is_debt,
        created_at: now.clone(),
        updated_at: now,
    })
}

#[tauri::command]
pub fn update_recurring(id: String, input: UpdateRecurringInput, state: State<DbState>) -> AppResult<RecurringTransaction> {
    let conn = state.write_conn.lock().unwrap();
    update_recurring_inner(&conn, id, input)
}

pub(crate) fn update_recurring_inner(conn: &rusqlite::Connection, id: String, input: UpdateRecurringInput) -> AppResult<RecurringTransaction> {
    let now = now_utc();

    let current = conn.query_row(
        "SELECT account_id, payee, description, amount, kind, category_id,
                transfer_to_account_id, frequency, start_date, end_date, next_date,
                is_active, auto_post, is_debt
         FROM recurring_transactions WHERE id = ?1",
        [&id],
        |row| Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, Option<String>>(6)?,
            row.get::<_, String>(7)?,
            row.get::<_, String>(8)?,
            row.get::<_, Option<String>>(9)?,
            row.get::<_, String>(10)?,
            row.get::<_, i64>(11)?,
            row.get::<_, i64>(12)?,
            row.get::<_, i64>(13)?,
        )),
    ).map_err(|_| AppError::NotFound(format!("recurring transaction {id}")))?;

    // Only what the caller sends is checked, so a legacy bad row can still be paused.
    if let Some(amount) = input.amount {
        validate_amount(amount)?;
    }
    if let Some(ref d) = input.start_date {
        validate_date(d, "start_date")?;
    }
    if let Some(Some(ref d)) = input.end_date {
        validate_date(d, "end_date")?;
    }
    if let Some(ref d) = input.next_date {
        validate_date(d, "next_date")?;
    }
    let pausing = input.is_active == Some(false);

    let account_id = input.account_id.unwrap_or(current.0);
    let payee = input.payee.unwrap_or(current.1);
    let description = input.description.unwrap_or(current.2);
    let amount = input.amount.unwrap_or(current.3);
    let kind = input.kind.unwrap_or(current.4);
    let category_id = input.category_id.unwrap_or(current.5);
    let transfer_to = input
        .transfer_to_account_id
        .unwrap_or(current.6)
        .filter(|_| kind == "transfer");
    let frequency = input.frequency.unwrap_or(current.7);
    let start_date = input.start_date.unwrap_or(current.8);
    let end_date = input.end_date.unwrap_or(current.9);
    let next_date = input.next_date.unwrap_or(current.10);
    let is_active = input.is_active.map(|b| b as i64).unwrap_or(current.11);
    let auto_post = input.auto_post.map(|b| b as i64).unwrap_or(current.12);
    let is_debt = input.is_debt.map(|b| b as i64).unwrap_or(current.13);

    validate_frequency(&frequency)?;
    if !pausing {
        validate_transfer_target(&kind, &account_id, transfer_to.as_deref())?;
    }

    conn.execute(
        "UPDATE recurring_transactions SET
         account_id=?1, payee=?2, description=?3, amount=?4, kind=?5,
         category_id=?6, transfer_to_account_id=?7, frequency=?8,
         start_date=?9, end_date=?10, next_date=?11, is_active=?12,
         auto_post=?13, updated_at=?14, is_debt=?15
         WHERE id=?16",
        rusqlite::params![
            account_id, payee, description, amount, kind,
            category_id, transfer_to, frequency,
            start_date, end_date, next_date, is_active,
            auto_post, now, is_debt, id,
        ],
    )?;

    let created_at: String = conn.query_row(
        "SELECT created_at FROM recurring_transactions WHERE id = ?1", [&id], |r| r.get(0)
    ).map_err(|_| AppError::NotFound(format!("recurring transaction {id}")))?;

    Ok(RecurringTransaction {
        id,
        account_id,
        payee,
        description,
        amount,
        kind,
        category_id,
        transfer_to_account_id: transfer_to,
        frequency,
        start_date,
        end_date,
        next_date,
        is_active: is_active != 0,
        auto_post: auto_post != 0,
        is_debt: is_debt != 0,
        created_at,
        updated_at: now,
    })
}

#[tauri::command]
pub fn delete_recurring(id: String, state: State<DbState>) -> AppResult<()> {
    let conn = state.write_conn.lock().unwrap();
    let affected = conn.execute("DELETE FROM recurring_transactions WHERE id = ?1", [&id])?;
    if affected == 0 {
        return Err(AppError::NotFound(format!("recurring transaction {id}")));
    }
    Ok(())
}

#[tauri::command]
pub fn toggle_recurring_active(id: String, state: State<DbState>) -> AppResult<RecurringTransaction> {
    let conn = state.write_conn.lock().unwrap();
    let now = now_utc();

    let current_active: i64 = conn.query_row(
        "SELECT is_active FROM recurring_transactions WHERE id = ?1",
        [&id],
        |r| r.get(0),
    ).map_err(|_| AppError::NotFound(format!("recurring transaction {id}")))?;

    let new_active = if current_active != 0 { 0i64 } else { 1i64 };

    conn.execute(
        "UPDATE recurring_transactions SET is_active = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![new_active, now, id],
    )?;

    drop(conn);

    let read = state.read_conn.lock().unwrap();
    read.query_row(
        &format!("SELECT {SELECT_COLS} FROM recurring_transactions WHERE id = ?1"),
        [&id],
        |row| row_to_recurring(row),
    )
    .map_err(|_| AppError::NotFound(format!("recurring transaction {id}")))
}

#[tauri::command]
pub fn check_due_recurring(state: State<DbState>) -> AppResult<Vec<DueRecurringItem>> {
    let conn = state.read_conn.lock().unwrap();
    check_due_recurring_inner(&conn, &chrono::Local::now().format("%Y-%m-%d").to_string())
}

fn check_due_recurring_inner(conn: &rusqlite::Connection, today: &str) -> AppResult<Vec<DueRecurringItem>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_COLS} FROM recurring_transactions
         WHERE is_active = 1 AND next_date <= ?1
         AND (end_date IS NULL OR end_date >= next_date)
         AND (kind != 'transfer' OR transfer_to_account_id IS NOT NULL)
         ORDER BY next_date ASC"
    ))?;

    let items = stmt.query_map([today], |row| row_to_recurring(row))?
        .collect::<Result<Vec<_>, _>>()?;

    let today_date = NaiveDate::parse_from_str(today, "%Y-%m-%d")
        .map_err(|e| AppError::Validation(format!("Invalid today date: {e}")))?;

    let mut due_items = Vec::new();
    for item in items {
        // Leave out what generate_recurring_transactions_inner would skip.
        let (Ok(next), Ok(start)) = (
            NaiveDate::parse_from_str(&item.next_date, "%Y-%m-%d"),
            NaiveDate::parse_from_str(&item.start_date, "%Y-%m-%d"),
        ) else { continue };
        let anchor_day = start.day();
        let mut count = 0i64;
        let mut cursor = next;
        while cursor <= today_date {
            let end_ok = item.end_date.as_ref().map_or(true, |ed| {
                NaiveDate::parse_from_str(ed, "%Y-%m-%d")
                    .map_or(false, |end| cursor <= end)
            });
            if !end_ok { break; }
            count += 1;
            cursor = calculate_next_date_from(cursor, &item.frequency, anchor_day);
        }

        if count > 0 {
            due_items.push(DueRecurringItem {
                recurring: item,
                missed_count: count,
            });
        }
    }

    Ok(due_items)
}

#[tauri::command]
pub fn generate_recurring_transactions(state: State<DbState>) -> AppResult<GenerateResult> {
    let conn = state.write_conn.lock().unwrap();
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    generate_recurring_transactions_inner(&conn, &today, false)
}

/// Post the due items marked auto-post; the rest wait for the user to confirm.
#[tauri::command]
pub fn auto_post_recurring(state: State<DbState>) -> AppResult<GenerateResult> {
    let conn = state.write_conn.lock().unwrap();
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    generate_recurring_transactions_inner(&conn, &today, true)
}

pub(crate) fn generate_recurring_transactions_inner(
    conn: &rusqlite::Connection,
    today: &str,
    auto_post_only: bool,
) -> AppResult<GenerateResult> {
    let today_date = NaiveDate::parse_from_str(&today, "%Y-%m-%d")
        .map_err(|e| AppError::Validation(format!("Invalid today date: {e}")))?;

    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_COLS} FROM recurring_transactions
         WHERE is_active = 1 AND next_date <= ?1
         AND (end_date IS NULL OR end_date >= next_date)
         AND (auto_post = 1 OR NOT ?2)
         ORDER BY next_date ASC"
    ))?;

    let items = stmt.query_map(rusqlite::params![today, auto_post_only], |row| row_to_recurring(row))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let now = now_utc();
    let mut total_generated = 0i64;
    let mut items_processed = 0i64;

    // unchecked_transaction needed because we already hold the conn lock
    // and the standard transaction() requires exclusive &mut which conflicts.
    // This is safe because write_conn is Mutex-protected — only one caller at a time.
    let tx = conn.unchecked_transaction()?;

    for item in &items {
        // A broken item is skipped, next_date untouched, so it can't block the others.
        let (Ok(mut cursor), Ok(start)) = (
            NaiveDate::parse_from_str(&item.next_date, "%Y-%m-%d"),
            NaiveDate::parse_from_str(&item.start_date, "%Y-%m-%d"),
        ) else {
            continue;
        };
        if item.kind == "transfer" && item.transfer_to_account_id.is_none() {
            continue;
        }
        let anchor_day = start.day();

        while cursor <= today_date {
            let end_ok = item.end_date.as_ref().map_or(true, |ed| {
                NaiveDate::parse_from_str(ed, "%Y-%m-%d")
                    .map_or(false, |end| cursor <= end)
            });
            if !end_ok { break; }

            let tx_id = Uuid::new_v4().to_string();
            let date_str = cursor.format("%Y-%m-%d").to_string();

            if item.kind == "transfer" {
                let to_account_id = item.transfer_to_account_id.as_deref();
                let group_id = Uuid::new_v4().to_string();

                // Outgoing leg (negative)
                tx.execute(
                    "INSERT INTO transactions
                     (id, account_id, date, amount, kind, category_id, payee, description,
                      is_cleared, transfer_group_id, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, 'transfer', NULL, ?5, ?6, 0, ?7, ?8, ?9)",
                    rusqlite::params![
                        tx_id, item.account_id, date_str, -item.amount.abs(),
                        item.payee, item.description, group_id, now, now,
                    ],
                )?;

                // Incoming leg (positive)
                let tx_id2 = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO transactions
                     (id, account_id, date, amount, kind, category_id, payee, description,
                      is_cleared, transfer_group_id, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, 'transfer', NULL, ?5, ?6, 0, ?7, ?8, ?9)",
                    rusqlite::params![
                        tx_id2, to_account_id, date_str, item.amount.abs(),
                        item.payee, item.description, group_id, now, now,
                    ],
                )?;
            } else {
                tx.execute(
                    "INSERT INTO transactions
                     (id, account_id, date, amount, kind, category_id, payee, description,
                      is_cleared, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9, ?10)",
                    rusqlite::params![
                        tx_id, item.account_id, date_str, item.amount, item.kind,
                        item.category_id, item.payee, item.description, now, now,
                    ],
                )?;
            }

            total_generated += 1;
            cursor = calculate_next_date_from(cursor, &item.frequency, anchor_day);
        }

        // Advance next_date
        let new_next = cursor.format("%Y-%m-%d").to_string();
        tx.execute(
            "UPDATE recurring_transactions SET next_date = ?1, updated_at = ?2 WHERE id = ?3",
            rusqlite::params![new_next, now, item.id],
        )?;

        // Deactivate if past end_date
        if let Some(ref ed) = item.end_date {
            if let Ok(end) = NaiveDate::parse_from_str(ed, "%Y-%m-%d") {
                if cursor > end {
                    tx.execute(
                        "UPDATE recurring_transactions SET is_active = 0, updated_at = ?1 WHERE id = ?2",
                        rusqlite::params![now, item.id],
                    )?;
                }
            }
        }

        items_processed += 1;
    }

    tx.commit()?;

    Ok(GenerateResult {
        generated_count: total_generated,
        items_processed,
    })
}

fn validate_amount(amount: i64) -> AppResult<()> {
    if amount <= 0 {
        return Err(AppError::Validation("Amount must be greater than zero".into()));
    }
    Ok(())
}

fn validate_date(s: &str, field: &str) -> AppResult<()> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map_err(|_| AppError::Validation(format!("{field} must be YYYY-MM-DD, got: {s}")))?;
    Ok(())
}

fn validate_transfer_target(kind: &str, account_id: &str, transfer_to: Option<&str>) -> AppResult<()> {
    if kind != "transfer" {
        return Ok(());
    }
    match transfer_to {
        None => Err(AppError::Validation("Transfers require transfer_to_account_id".into())),
        Some(to) if to == account_id => Err(AppError::Validation(
            "transfer_to_account_id must differ from account_id".into(),
        )),
        Some(_) => Ok(()),
    }
}

fn validate_frequency(freq: &str) -> AppResult<()> {
    match freq {
        "daily" | "weekly" | "biweekly" | "monthly" | "quarterly" | "yearly" => Ok(()),
        _ => Err(AppError::Validation(format!("Invalid frequency: {freq}"))),
    }
}

/// `anchor_day` is the day of month of the original start date; month-based
/// frequencies use it (clamped to the target month's length) so a 31st schedule
/// returns to the 31st after a short month.
pub fn calculate_next_date_from(current: NaiveDate, frequency: &str, anchor_day: u32) -> NaiveDate {
    match frequency {
        "daily" => current + chrono::Duration::days(1),
        "weekly" => current + chrono::Duration::weeks(1),
        "biweekly" => current + chrono::Duration::weeks(2),
        "monthly" => add_months(current, 1, anchor_day),
        "quarterly" => add_months(current, 3, anchor_day),
        "yearly" => add_months(current, 12, anchor_day),
        _ => current + chrono::Duration::days(1), // fallback
    }
}

fn add_months(date: NaiveDate, months: u32, anchor_day: u32) -> NaiveDate {
    let total_months = date.month0() + months;
    let new_year = date.year() + (total_months / 12) as i32;
    let new_month = (total_months % 12) + 1;

    // Clamp day to last day of target month
    let max_day = days_in_month(new_year, new_month);
    let day = anchor_day.min(max_day);

    NaiveDate::from_ymd_opt(new_year, new_month, day)
        .unwrap_or(date)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    // Next month's first day minus one day
    if month == 12 {
        31
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
            .unwrap_or_else(|| NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap())
            .pred_opt()
            .unwrap()
            .day()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::{run_migrations, seed_test_data};
    use rusqlite::Connection;

    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_test_data(&conn).unwrap();
        conn
    }

    fn two_accounts(conn: &Connection) -> (String, String) {
        let mut stmt = conn.prepare("SELECT id FROM accounts ORDER BY id LIMIT 2").unwrap();
        let ids = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap()
            .collect::<Result<Vec<_>, _>>().unwrap();
        (ids[0].clone(), ids[1].clone())
    }

    fn input(from: &str, to: Option<&str>, amount: i64) -> CreateRecurringInput {
        CreateRecurringInput {
            account_id: from.to_string(),
            payee: Some("Savings".into()),
            description: None,
            amount,
            kind: "transfer".into(),
            category_id: None,
            transfer_to_account_id: to.map(String::from),
            frequency: "monthly".into(),
            start_date: "2026-01-01".into(),
            end_date: None,
            auto_post: None,
            is_debt: None,
        }
    }

    #[test]
    fn recurring_transfer_signs() {
        let conn = test_conn();
        let (from, to) = two_accounts(&conn);

        // Negative stored amount must still yield -abs / +abs legs.
        create_recurring_inner(&conn, input(&from, Some(&to), 2500)).unwrap();
        conn.execute("UPDATE recurring_transactions SET amount = -2500", []).unwrap();
        let res = generate_recurring_transactions_inner(&conn, "2026-01-15", false).unwrap();
        assert_eq!(res.generated_count, 1);

        let out: i64 = conn.query_row(
            "SELECT amount FROM transactions WHERE kind='transfer' AND account_id=?1 AND date='2026-01-01'",
            [&from], |r| r.get(0)).unwrap();
        let inc: i64 = conn.query_row(
            "SELECT amount FROM transactions WHERE kind='transfer' AND account_id=?1 AND date='2026-01-01'",
            [&to], |r| r.get(0)).unwrap();
        assert_eq!(out, -2500);
        assert_eq!(inc, 2500);
    }

    fn next_date(conn: &Connection, id: &str) -> String {
        conn.query_row("SELECT next_date FROM recurring_transactions WHERE id = ?1", [id], |r| r.get(0)).unwrap()
    }

    fn txn_count(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM transactions", [], |r| r.get(0)).unwrap()
    }

    /// A legacy bad row: a transfer whose target account is gone.
    fn broken_transfer(conn: &Connection) -> String {
        let (from, to) = two_accounts(conn);
        let rec = create_recurring_inner(conn, input(&from, Some(&to), 1000)).unwrap();
        conn.execute("UPDATE recurring_transactions SET transfer_to_account_id = NULL WHERE id = ?1", [&rec.id]).unwrap();
        rec.id
    }

    fn update(conn: &Connection, id: &str, json: serde_json::Value) -> AppResult<RecurringTransaction> {
        update_recurring_inner(conn, id.to_string(), serde_json::from_value(json).unwrap())
    }

    #[test]
    fn recurring_transfer_without_target_is_skipped_and_keeps_next_date() {
        let conn = test_conn();
        let broken = broken_transfer(&conn);
        let before = txn_count(&conn);

        let res = generate_recurring_transactions_inner(&conn, "2026-01-15", false).unwrap();
        assert_eq!((res.generated_count, res.items_processed), (0, 0));
        assert_eq!(next_date(&conn, &broken), "2026-01-01");
        assert_eq!(txn_count(&conn), before);
        assert!(conn.is_autocommit());
    }

    #[test]
    fn due_check_leaves_out_items_that_cannot_be_generated() {
        let conn = test_conn();
        let (from, to) = two_accounts(&conn);
        let broken = create_recurring_inner(&conn, input(&from, Some(&to), 1000)).unwrap();
        let bad_date = create_recurring_inner(&conn, input(&from, Some(&to), 1000)).unwrap();
        let healthy = create_recurring_inner(&conn, input(&from, Some(&to), 1000)).unwrap();
        conn.execute("UPDATE recurring_transactions SET transfer_to_account_id = NULL WHERE id = ?1", [&broken.id]).unwrap();
        conn.execute("UPDATE recurring_transactions SET start_date = '2026-13-99' WHERE id = ?1", [&bad_date.id]).unwrap();

        let due = check_due_recurring_inner(&conn, "2026-02-15").unwrap();
        let found: Vec<_> = due.iter().map(|d| (d.recurring.id.clone(), d.missed_count)).collect();
        assert_eq!(found, [(healthy.id, 2)]);
    }

    #[test]
    fn one_broken_item_does_not_block_the_others() {
        let conn = test_conn();
        let broken = broken_transfer(&conn);
        let (from, to) = two_accounts(&conn);
        let healthy = create_recurring_inner(&conn, input(&from, Some(&to), 1000)).unwrap();
        let bad_date = create_recurring_inner(&conn, input(&from, Some(&to), 1000)).unwrap();
        conn.execute("UPDATE recurring_transactions SET next_date = '2026-01-xx' WHERE id = ?1", [&bad_date.id]).unwrap();

        let res = generate_recurring_transactions_inner(&conn, "2026-01-15", false).unwrap();
        assert_eq!((res.generated_count, res.items_processed), (1, 1));
        assert_eq!(next_date(&conn, &healthy.id), "2026-02-01");
        assert_eq!(next_date(&conn, &broken), "2026-01-01");
    }

    #[test]
    fn broken_transfer_can_be_paused() {
        let conn = test_conn();
        let broken = broken_transfer(&conn);
        assert!(!update(&conn, &broken, serde_json::json!({"isActive": false})).unwrap().is_active);
    }

    #[test]
    fn rejects_non_positive_amounts_and_invalid_dates() {
        let conn = test_conn();
        let (from, to) = two_accounts(&conn);
        for amount in [0, -100] {
            assert!(create_recurring_inner(&conn, input(&from, Some(&to), amount)).is_err());
        }
        let mut bad = input(&from, Some(&to), 100);
        bad.start_date = "2026-02-30".into();
        assert!(create_recurring_inner(&conn, bad).is_err());

        let rec = create_recurring_inner(&conn, input(&from, Some(&to), 100)).unwrap();
        for json in [
            serde_json::json!({"amount": 0}),
            serde_json::json!({"startDate": "soon"}),
            serde_json::json!({"endDate": "2026-13-01"}),
            serde_json::json!({"nextDate": ""}),
        ] {
            assert!(update(&conn, &rec.id, json.clone()).is_err(), "{json}");
        }
    }

    #[test]
    fn null_clears_category_end_date_and_transfer_target() {
        let conn = test_conn();
        let (from, to) = two_accounts(&conn);
        let food: String = conn.query_row("SELECT id FROM categories WHERE name = 'Food'", [], |r| r.get(0)).unwrap();
        let mut new = input(&from, None, 100);
        new.kind = "expense".into();
        new.category_id = Some(food.clone());
        new.end_date = Some("2026-12-31".into());
        let rec = create_recurring_inner(&conn, new).unwrap();

        let kept = update(&conn, &rec.id, serde_json::json!({"payee": "x"})).unwrap();
        assert_eq!((kept.category_id, kept.end_date), (Some(food), Some("2026-12-31".to_string())));
        let cleared = update(&conn, &rec.id, serde_json::json!({"categoryId": null, "endDate": null})).unwrap();
        assert_eq!((cleared.category_id, cleared.end_date), (None, None));

        // Paused, so clearing the target alone is allowed.
        let transfer = create_recurring_inner(&conn, input(&from, Some(&to), 100)).unwrap();
        let paused = update(&conn, &transfer.id,
            serde_json::json!({"isActive": false, "transferToAccountId": null})).unwrap();
        assert_eq!(paused.transfer_to_account_id, None);

        // Changing kind away from transfer drops the target.
        let transfer = create_recurring_inner(&conn, input(&from, Some(&to), 100)).unwrap();
        let changed = update(&conn, &transfer.id, serde_json::json!({"kind": "expense"})).unwrap();
        assert_eq!(changed.transfer_to_account_id, None);
        let stored: Option<String> = conn.query_row(
            "SELECT transfer_to_account_id FROM recurring_transactions WHERE id = ?1",
            [&transfer.id], |r| r.get(0)).unwrap();
        assert_eq!(stored, None);
    }

    #[test]
    fn auto_post_only_generates_auto_post_items() {
        let conn = test_conn();
        let (from, to) = two_accounts(&conn);
        let manual = create_recurring_inner(&conn, input(&from, Some(&to), 100)).unwrap();
        let mut new = input(&from, Some(&to), 200);
        new.auto_post = Some(true);
        let auto = create_recurring_inner(&conn, new).unwrap();

        let res = generate_recurring_transactions_inner(&conn, "2026-01-15", true).unwrap();
        assert_eq!((res.generated_count, res.items_processed), (1, 1));
        assert_eq!(next_date(&conn, &auto.id), "2026-02-01");
        assert_eq!(next_date(&conn, &manual.id), "2026-01-01");
    }

    #[test]
    fn recurring_transfer_target_validated_on_create_and_update() {
        let conn = test_conn();
        let (from, to) = two_accounts(&conn);
        assert!(create_recurring_inner(&conn, input(&from, None, 1000)).is_err());
        assert!(create_recurring_inner(&conn, input(&from, Some(&from), 1000)).is_err());

        let rec = create_recurring_inner(&conn, input(&from, Some(&to), 1000)).unwrap();
        let upd = UpdateRecurringInput {
            account_id: Some(to.clone()),
            payee: None, description: None, amount: None, kind: None,
            category_id: None, transfer_to_account_id: None, frequency: None,
            start_date: None, end_date: None, next_date: None,
            is_active: None, auto_post: None,
            is_debt: None,
        };
        // account_id now equals existing transfer_to → rejected.
        assert!(update_recurring_inner(&conn, rec.id, upd).is_err());
    }

    #[test]
    fn test_calculate_next_date_daily() {
        let d = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
        assert_eq!(calculate_next_date_from(d, "daily", d.day()), NaiveDate::from_ymd_opt(2026, 3, 16).unwrap());
    }

    #[test]
    fn test_calculate_next_date_weekly() {
        let d = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
        assert_eq!(calculate_next_date_from(d, "weekly", d.day()), NaiveDate::from_ymd_opt(2026, 3, 22).unwrap());
    }

    #[test]
    fn test_calculate_next_date_biweekly() {
        let d = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
        assert_eq!(calculate_next_date_from(d, "biweekly", d.day()), NaiveDate::from_ymd_opt(2026, 3, 29).unwrap());
    }

    #[test]
    fn test_calculate_next_date_monthly() {
        let d = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        assert_eq!(calculate_next_date_from(d, "monthly", d.day()), NaiveDate::from_ymd_opt(2026, 2, 15).unwrap());
    }

    #[test]
    fn test_calculate_next_date_monthly_31st_to_feb() {
        // Jan 31 monthly → Feb 28 (non-leap year 2026)
        let d = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
        assert_eq!(calculate_next_date_from(d, "monthly", d.day()), NaiveDate::from_ymd_opt(2026, 2, 28).unwrap());
    }

    #[test]
    fn test_calculate_next_date_monthly_31st_to_feb_leap() {
        // Jan 31 monthly → Feb 29 (leap year 2028)
        let d = NaiveDate::from_ymd_opt(2028, 1, 31).unwrap();
        assert_eq!(calculate_next_date_from(d, "monthly", d.day()), NaiveDate::from_ymd_opt(2028, 2, 29).unwrap());
    }

    #[test]
    fn test_calculate_next_date_quarterly() {
        let d = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        assert_eq!(calculate_next_date_from(d, "quarterly", d.day()), NaiveDate::from_ymd_opt(2026, 4, 15).unwrap());
    }

    #[test]
    fn test_calculate_next_date_yearly() {
        let d = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
        assert_eq!(calculate_next_date_from(d, "yearly", d.day()), NaiveDate::from_ymd_opt(2027, 3, 15).unwrap());
    }

    #[test]
    fn test_calculate_next_date_yearly_leap_day() {
        // Feb 29 yearly → Feb 28 (next non-leap year)
        let d = NaiveDate::from_ymd_opt(2028, 2, 29).unwrap();
        assert_eq!(calculate_next_date_from(d, "yearly", d.day()), NaiveDate::from_ymd_opt(2029, 2, 28).unwrap());
    }

    #[test]
    fn monthly_31st_returns_to_31st() {
        let jan = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
        let feb = calculate_next_date_from(jan, "monthly", 31);
        assert_eq!(feb, NaiveDate::from_ymd_opt(2026, 2, 28).unwrap());
        let mar = calculate_next_date_from(feb, "monthly", 31);
        assert_eq!(mar, NaiveDate::from_ymd_opt(2026, 3, 31).unwrap());
    }

    #[test]
    fn test_days_in_month() {
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2028, 2), 29);
        assert_eq!(days_in_month(2026, 1), 31);
        assert_eq!(days_in_month(2026, 4), 30);
        assert_eq!(days_in_month(2026, 12), 31);
    }
}
