use std::collections::HashMap;
use tauri::State;
use uuid::Uuid;
use crate::commands::reconciliation::IS_RECONCILED;
use crate::db::DbState;
use crate::error::{AppError, AppResult};
use crate::helpers::timestamps::now_utc;
use crate::models::tag::TagBrief;
use crate::models::transaction::{
    CreateTransactionInput, CreateTransferInput, Transaction, TransactionFilters,
    TransactionPage, UpdateTransactionInput,
};

// ── Helper: map a row to Transaction ────────────────────────────────────────

pub(crate) fn row_to_transaction(row: &rusqlite::Row<'_>) -> rusqlite::Result<Transaction> {
    Ok(Transaction {
        id: row.get(0)?,
        account_id: row.get(1)?,
        date: row.get(2)?,
        amount: row.get(3)?,
        kind: row.get(4)?,
        category_id: row.get(5)?,
        payee: row.get(6)?,
        description: row.get(7)?,
        is_cleared: row.get::<_, i64>(8)? != 0,
        is_split: row.get::<_, i64>(9)? != 0,
        transfer_group_id: row.get(10)?,
        import_batch_id: row.get(11)?,
        created_at: row.get(12)?,
        updated_at: row.get(13)?,
        category_name: row.get(14)?,
        category_color: row.get(15)?,
        tags: vec![],
    })
}

pub(crate) const SELECT: &str = "
    SELECT t.id, t.account_id, t.date, t.amount, t.kind,
           t.category_id, t.payee, t.description, t.is_cleared, t.is_split,
           t.transfer_group_id, t.import_batch_id, t.created_at, t.updated_at,
           c.name AS category_name, c.color AS category_color
    FROM transactions t
    LEFT JOIN categories c ON t.category_id = c.id
";

// ── Commands ─────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn create_transaction(
    input: CreateTransactionInput,
    state: State<DbState>,
) -> AppResult<Transaction> {
    let conn = state.write_conn.lock().unwrap();
    create_transaction_inner(&conn, input)
}

pub(crate) fn create_transaction_inner(
    conn: &rusqlite::Connection,
    input: CreateTransactionInput,
) -> AppResult<Transaction> {
    // A transfer needs both legs; create_transfer makes them.
    if input.kind == "transfer" {
        return Err(AppError::Validation("Use a transfer to move money between accounts".to_string()));
    }
    if input.amount <= 0 {
        return Err(AppError::Validation("Amount must be greater than zero".to_string()));
    }

    let id = Uuid::new_v4().to_string();
    let now = now_utc();
    let payee = input.payee.unwrap_or_default();
    let description = input.description.unwrap_or_default();
    let is_cleared = input.is_cleared.unwrap_or(false) as i64;

    conn.execute(
        "INSERT INTO transactions
         (id, account_id, date, amount, kind, category_id, payee, description,
          is_cleared, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        rusqlite::params![
            id, input.account_id, input.date, input.amount, input.kind,
            input.category_id, payee, description, is_cleared, now, now
        ],
    )?;

    let sql = format!("{SELECT} WHERE t.id = ?1");
    conn.query_row(&sql, [&id], row_to_transaction)
        .map_err(|_| AppError::NotFound(format!("transaction {id}")))
}

#[tauri::command]
pub fn get_transaction(id: String, state: State<DbState>) -> AppResult<Transaction> {
    let conn = state.read_conn.lock().unwrap();
    let sql = format!("{SELECT} WHERE t.id = ?1");
    conn.query_row(&sql, [&id], row_to_transaction)
        .map_err(|_| AppError::NotFound(format!("transaction {id}")))
}

#[tauri::command]
pub fn update_transaction(
    id: String,
    input: UpdateTransactionInput,
    state: State<DbState>,
) -> AppResult<Transaction> {
    let conn = state.write_conn.lock().unwrap();
    update_transaction_inner(&conn, id, input)
}

pub(crate) fn update_transaction_inner(
    conn: &rusqlite::Connection,
    id: String,
    input: UpdateTransactionInput,
) -> AppResult<Transaction> {
    let now = now_utc();

    let current = conn.query_row(
        "SELECT date, amount, kind, category_id, payee, description, is_cleared,
                transfer_group_id, is_split
         FROM transactions WHERE id = ?1",
        [&id],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, i64>(8)?,
            ))
        },
    )
    .map_err(|_| AppError::NotFound(format!("transaction {id}")))?;

    if current.8 != 0 && input.amount.is_some_and(|a| a != current.1) {
        return Err(AppError::Validation(
            "Cannot change the amount of a split transaction; delete its splits first".to_string(),
        ));
    }

    if let Some(ref new_kind) = input.kind {
        if *new_kind != current.2 {
            if current.2 == "transfer" || new_kind == "transfer" {
                return Err(AppError::Validation(
                    "Cannot change a transaction to or from a transfer".to_string(),
                ));
            }
            if current.8 != 0 {
                return Err(AppError::Validation(
                    "Cannot change the kind of a split transaction; delete its splits first".to_string(),
                ));
            }
        }
    }
    // Transfer legs are signed; income and expense are always positive.
    if current.2 != "transfer" && input.amount.is_some_and(|a| a <= 0) {
        return Err(AppError::Validation("Amount must be greater than zero".to_string()));
    }

    let date_changed = input.date.is_some();
    let amount_changed = input.amount.is_some();
    let date = input.date.unwrap_or(current.0);
    let amount = input.amount.unwrap_or(current.1);
    let kind = input.kind.unwrap_or(current.2);
    let category_id = input.category_id.unwrap_or(current.3);
    let payee = input.payee.unwrap_or(current.4);
    let description = input.description.unwrap_or(current.5);
    let is_cleared = input.is_cleared.map(|b| b as i64).unwrap_or(current.6);
    let transfer_group_id = current.7;

    let tx = conn.unchecked_transaction()?;

    tx.execute(
        "UPDATE transactions SET date=?1, amount=?2, kind=?3, category_id=?4,
         payee=?5, description=?6, is_cleared=?7, updated_at=?8 WHERE id=?9",
        rusqlite::params![date, amount, kind, category_id, payee, description, is_cleared, now, id],
    )?;

    // Keep the peer leg of a transfer in step: same date, opposite amount.
    if let Some(group_id) = transfer_group_id {
        if date_changed {
            tx.execute(
                "UPDATE transactions SET date=?1, updated_at=?2
                 WHERE transfer_group_id=?3 AND id != ?4",
                rusqlite::params![date, now, group_id, id],
            )?;
        }
        if amount_changed {
            tx.execute(
                "UPDATE transactions SET amount=?1, updated_at=?2
                 WHERE transfer_group_id=?3 AND id != ?4",
                rusqlite::params![-amount, now, group_id, id],
            )?;
        }
    }

    tx.commit()?;

    let sql = format!("{SELECT} WHERE t.id = ?1");
    conn.query_row(&sql, [&id], row_to_transaction)
        .map_err(|_| AppError::NotFound(format!("transaction {id}")))
}

#[tauri::command]
pub fn delete_transaction(id: String, state: State<DbState>) -> AppResult<()> {
    let conn = state.write_conn.lock().unwrap();
    delete_transaction_inner(&conn, &id)
}

pub(crate) fn delete_transaction_inner(conn: &rusqlite::Connection, id: &str) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    let (kind, group_id): (String, Option<String>) = tx
        .query_row(
            "SELECT kind, transfer_group_id FROM transactions WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::NotFound(format!("transaction {id}")))?;

    let group_id = group_id.filter(|_| kind == "transfer");

    // Deleting a transfer deletes both sides, so either side can block it.
    let reconciled: bool = tx.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM transactions t
             WHERE (t.id = ?1 OR t.transfer_group_id = ?2) AND {IS_RECONCILED})"
        ),
        rusqlite::params![id, group_id],
        |r| r.get(0),
    )?;
    if reconciled {
        return Err(AppError::Validation(
            "Cannot delete this transaction: it is part of a completed reconciliation. Nothing was deleted.".into(),
        ));
    }

    match group_id {
        Some(g) => tx.execute("DELETE FROM transactions WHERE transfer_group_id = ?1", [&g])?,
        None => tx.execute("DELETE FROM transactions WHERE id = ?1", [id])?,
    };
    tx.commit()?;
    Ok(())
}

#[tauri::command]
pub fn get_transactions(
    filters: TransactionFilters,
    state: State<DbState>,
) -> AppResult<TransactionPage> {
    let conn = state.read_conn.lock().unwrap();
    get_transactions_inner(&conn, filters)
}

pub(crate) fn get_transactions_inner(
    conn: &rusqlite::Connection,
    filters: TransactionFilters,
) -> AppResult<TransactionPage> {
    let page = filters.page.unwrap_or(0).max(0);
    let page_size = filters.page_size.unwrap_or(50).clamp(1, 200);

    // Build WHERE clauses dynamically
    let mut conditions: Vec<String> = vec![];
    let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![];

    if let Some(ref account_id) = filters.account_id {
        conditions.push(format!("t.account_id = ?{}", params.len() + 1));
        params.push(Box::new(account_id.clone()));
    }
    if let Some(ref kind) = filters.kind {
        conditions.push(format!("t.kind = ?{}", params.len() + 1));
        params.push(Box::new(kind.clone()));
    }
    if let Some(ref category_id) = filters.category_id {
        // A split transaction belongs to its split categories, not the parent's.
        let n = params.len() + 1;
        conditions.push(format!(
            "((t.is_split = 0 AND t.category_id = ?{n})
              OR (t.is_split = 1 AND EXISTS (
                  SELECT 1 FROM transaction_splits ts
                  WHERE ts.transaction_id = t.id AND ts.category_id = ?{n})))"
        ));
        params.push(Box::new(category_id.clone()));
    }
    if let Some(ref tag_id) = filters.tag_id {
        conditions.push(format!(
            "t.id IN (SELECT transaction_id FROM transaction_tags WHERE tag_id = ?{})",
            params.len() + 1
        ));
        params.push(Box::new(tag_id.clone()));
    }
    if let Some(ref date_from) = filters.date_from {
        conditions.push(format!("t.date >= ?{}", params.len() + 1));
        params.push(Box::new(date_from.clone()));
    }
    if let Some(ref date_to) = filters.date_to {
        conditions.push(format!("t.date <= ?{}", params.len() + 1));
        params.push(Box::new(date_to.clone()));
    }
    if let Some(ref search) = filters.search {
        let pattern = format!("%{}%", search);
        conditions.push(format!(
            "(t.payee LIKE ?{} OR t.description LIKE ?{})",
            params.len() + 1,
            params.len() + 2
        ));
        params.push(Box::new(pattern.clone()));
        params.push(Box::new(pattern));
    }

    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    };

    // Count total
    let count_sql = format!(
        "SELECT COUNT(*) FROM transactions t LEFT JOIN categories c ON t.category_id = c.id {where_clause}"
    );
    let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();
    let total: i64 = conn.query_row(&count_sql, param_refs.as_slice(), |r| r.get(0))?;

    // Fetch page
    let offset = page * page_size;
    let items_sql = format!(
        "{SELECT} {where_clause} ORDER BY t.date DESC, t.created_at DESC LIMIT ?{} OFFSET ?{}",
        params.len() + 1,
        params.len() + 2
    );
    params.push(Box::new(page_size));
    params.push(Box::new(offset));
    let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();

    let mut stmt = conn.prepare(&items_sql)?;
    let mut items: Vec<Transaction> = stmt
        .query_map(param_refs.as_slice(), row_to_transaction)?
        .collect::<Result<Vec<_>, _>>()?;

    // Batch-load tags for all fetched transactions
    if !items.is_empty() {
        let ids: Vec<&str> = items.iter().map(|t| t.id.as_str()).collect();
        let placeholders: Vec<String> = (1..=ids.len()).map(|i| format!("?{i}")).collect();
        let tag_sql = format!(
            "SELECT tt.transaction_id, tg.id, tg.name, tg.color
             FROM transaction_tags tt
             JOIN tags tg ON tt.tag_id = tg.id
             WHERE tt.transaction_id IN ({})",
            placeholders.join(",")
        );
        let tag_params: Vec<&dyn rusqlite::ToSql> =
            ids.iter().map(|id| id as &dyn rusqlite::ToSql).collect();
        let mut tag_stmt = conn.prepare(&tag_sql)?;
        let mut tag_map: HashMap<String, Vec<TagBrief>> = HashMap::new();
        let rows = tag_stmt.query_map(tag_params.as_slice(), |row| {
            Ok((
                row.get::<_, String>(0)?,
                TagBrief {
                    id: row.get(1)?,
                    name: row.get(2)?,
                    color: row.get(3)?,
                },
            ))
        })?;
        for row in rows {
            let (txn_id, tag) = row?;
            tag_map.entry(txn_id).or_default().push(tag);
        }
        for item in &mut items {
            if let Some(tags) = tag_map.remove(&item.id) {
                item.tags = tags;
            }
        }
    }

    Ok(TransactionPage { items, total, page, page_size })
}

#[tauri::command]
pub fn get_payees(search: String, state: State<DbState>) -> AppResult<Vec<String>> {
    let conn = state.read_conn.lock().unwrap();
    let pattern = format!("%{}%", search);
    let mut stmt = conn.prepare(
        "SELECT DISTINCT payee FROM transactions
         WHERE payee LIKE ?1 AND payee != ''
         ORDER BY payee ASC LIMIT 20",
    )?;
    let payees = stmt
        .query_map([&pattern], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(payees)
}

#[tauri::command]
pub fn create_transfer(
    input: CreateTransferInput,
    state: State<DbState>,
) -> AppResult<(Transaction, Transaction)> {
    let conn = state.write_conn.lock().unwrap();
    create_transfer_inner(&conn, input)
}

pub(crate) fn create_transfer_inner(
    conn: &rusqlite::Connection,
    input: CreateTransferInput,
) -> AppResult<(Transaction, Transaction)> {
    let now = now_utc();
    let group_id = Uuid::new_v4().to_string();
    let from_id = Uuid::new_v4().to_string();
    let to_id = Uuid::new_v4().to_string();
    let description = input.description.unwrap_or_default();

    // Validate different accounts
    if input.from_account_id == input.to_account_id {
        return Err(AppError::Validation("Transfer accounts must be different".to_string()));
    }
    if input.amount <= 0 {
        return Err(AppError::Validation("Transfer amount must be greater than zero".to_string()));
    }

    let tx = conn.unchecked_transaction()?;

    let insert = "INSERT INTO transactions
        (id, account_id, date, amount, kind, payee, description,
         is_cleared, transfer_group_id, created_at, updated_at)
        VALUES (?1,?2,?3,?4,'transfer',?5,?6,0,?7,?8,?9)";

    let from_payee = format!("Transfer to account");
    let to_payee = format!("Transfer from account");

    tx.execute(
        insert,
        rusqlite::params![from_id, input.from_account_id, input.date, -input.amount.abs(),
            from_payee, description, group_id, now, now],
    )?;

    tx.execute(
        insert,
        rusqlite::params![to_id, input.to_account_id, input.date, input.amount.abs(),
            to_payee, description, group_id, now, now],
    )?;

    tx.commit()?;

    let sql = format!("{SELECT} WHERE t.id = ?1");
    let fetch = |id: &str| {
        conn.query_row(&sql, [id], row_to_transaction)
            .map_err(|_| AppError::NotFound(format!("transaction {id}")))
    };
    Ok((fetch(&from_id)?, fetch(&to_id)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::{run_migrations, seed_test_data};
    use rusqlite::Connection;
    use serde_json::{json, Value};

    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_test_data(&conn).unwrap();
        conn
    }

    fn id_of(conn: &Connection, sql: &str) -> String {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn account(conn: &Connection) -> String {
        id_of(conn, "SELECT id FROM accounts WHERE name = 'Primary Checking'")
    }

    fn create(conn: &Connection, kind: &str, amount: i64, category: Option<&str>) -> AppResult<Transaction> {
        create_transaction_inner(conn, serde_json::from_value(json!({
            "accountId": account(conn), "date": "2026-05-01", "amount": amount,
            "kind": kind, "categoryId": category,
        })).unwrap())
    }

    fn update(conn: &Connection, id: &str, input: Value) -> AppResult<Transaction> {
        update_transaction_inner(conn, id.to_string(), serde_json::from_value(input).unwrap())
    }

    fn transfer(conn: &Connection) -> (Transaction, Transaction) {
        let to = id_of(conn, "SELECT id FROM accounts WHERE name = 'High-Yield Savings'");
        create_transfer_inner(conn, serde_json::from_value(json!({
            "fromAccountId": account(conn), "toAccountId": to, "amount": 500, "date": "2026-05-01",
        })).unwrap()).unwrap()
    }

    #[test]
    fn create_rejects_transfer_and_non_positive_amount() {
        let conn = test_conn();
        for (kind, amount) in [("transfer", 100), ("expense", 0), ("income", -100)] {
            assert!(matches!(create(&conn, kind, amount, None), Err(AppError::Validation(_))), "{kind} {amount}");
        }
        assert_eq!(create(&conn, "expense", 100, None).unwrap().amount, 100);
    }

    #[test]
    fn update_rejects_transfer_kind_change_bad_amount_and_split_kind() {
        let conn = test_conn();
        let plain = create(&conn, "expense", 100, None).unwrap();
        let (leg, _) = transfer(&conn);

        assert!(update(&conn, &plain.id, json!({"kind": "transfer"})).is_err());
        assert!(update(&conn, &leg.id, json!({"kind": "expense"})).is_err());
        assert!(update(&conn, &plain.id, json!({"amount": 0})).is_err());
        assert!(update(&conn, &plain.id, json!({"amount": -5})).is_err());
        // Transfer legs stay signed, and resending the same kind is fine.
        assert_eq!(update(&conn, &leg.id, json!({"kind": "transfer", "amount": -700})).unwrap().amount, -700);
        assert_eq!(update(&conn, &plain.id, json!({"kind": "income"})).unwrap().kind, "income");

        conn.execute("UPDATE transactions SET is_split = 1 WHERE id = ?1", [&plain.id]).unwrap();
        assert!(update(&conn, &plain.id, json!({"kind": "expense"})).is_err());
        assert!(update(&conn, &plain.id, json!({"kind": "income", "payee": "x"})).is_ok());
    }

    #[test]
    fn delete_follows_the_group_only_for_transfers() {
        let conn = test_conn();
        let (a, b) = transfer(&conn);
        // A non-transfer row that carries a group id (left by an old kind change).
        conn.execute("UPDATE transactions SET kind = 'expense', amount = 500 WHERE id = ?1", [&a.id]).unwrap();
        delete_transaction_inner(&conn, &a.id).unwrap();
        let peer: i64 = conn.query_row(
            "SELECT COUNT(*) FROM transactions WHERE id = ?1", [&b.id], |r| r.get(0)).unwrap();
        assert_eq!(peer, 1);
    }

    #[test]
    fn update_category_null_clears_and_missing_keeps() {
        let conn = test_conn();
        let food = id_of(&conn, "SELECT id FROM categories WHERE name = 'Food'");
        let t = create(&conn, "expense", 100, Some(&food)).unwrap();

        assert_eq!(update(&conn, &t.id, json!({"payee": "x"})).unwrap().category_id, Some(food));
        assert_eq!(update(&conn, &t.id, json!({"categoryId": null})).unwrap().category_id, None);
    }

    #[test]
    fn category_filter_matches_split_categories_not_parent() {
        let conn = test_conn();
        let food = id_of(&conn, "SELECT id FROM categories WHERE name = 'Food'");
        let transport = id_of(&conn, "SELECT id FROM categories WHERE name = 'Transportation'");
        let t = create(&conn, "expense", 1000, Some(&food)).unwrap();
        conn.execute("UPDATE transactions SET is_split = 1 WHERE id = ?1", [&t.id]).unwrap();
        conn.execute(
            "INSERT INTO transaction_splits (id, transaction_id, category_id, amount, description, created_at)
             VALUES ('s1', ?1, ?2, 1000, '', '')",
            [&t.id, &transport],
        ).unwrap();

        let found = |category: &str| -> bool {
            let filters = serde_json::from_value(json!({"categoryId": category, "dateFrom": "2026-05-01"})).unwrap();
            let page = get_transactions_inner(&conn, filters).unwrap();
            assert_eq!(page.total as usize, page.items.len());
            page.items.iter().any(|i| i.id == t.id)
        };
        assert!(found(&transport));
        assert!(!found(&food));
    }
}
