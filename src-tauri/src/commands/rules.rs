use regex::Regex;
use rusqlite::params;
use tauri::State;
use uuid::Uuid;

use crate::db::DbState;
use crate::error::{AppError, AppResult};
use crate::helpers::timestamps::now_utc;
use crate::models::rule::{CategorizationRule, CreateRuleInput, RuleTestResult, UpdateRuleInput};

fn row_to_rule(row: &rusqlite::Row) -> rusqlite::Result<CategorizationRule> {
    Ok(CategorizationRule {
        id: row.get(0)?,
        name: row.get(1)?,
        match_field: row.get(2)?,
        match_type: row.get(3)?,
        pattern: row.get(4)?,
        category_id: row.get(5)?,
        priority: row.get(6)?,
        is_active: row.get::<_, i64>(7)? != 0,
        apply_count: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

const RULE_COLS: &str = "id, name, match_field, match_type, pattern, category_id, priority, is_active, apply_count, created_at, updated_at";

fn validate_match_field(field: &str) -> AppResult<()> {
    match field {
        "payee" | "description" | "amount" => Ok(()),
        _ => Err(AppError::Validation(format!(
            "Invalid match_field '{}'. Must be payee, description, or amount",
            field
        ))),
    }
}

fn validate_match_type(mt: &str) -> AppResult<()> {
    match mt {
        "contains" | "starts_with" | "ends_with" | "exact" | "regex" => Ok(()),
        _ => Err(AppError::Validation(format!(
            "Invalid match_type '{}'. Must be contains, starts_with, ends_with, exact, or regex",
            mt
        ))),
    }
}

fn validate_regex_pattern(pattern: &str) -> AppResult<()> {
    Regex::new(pattern).map_err(|e| {
        AppError::Validation(format!("Invalid regex pattern '{}': {}", pattern, e))
    })?;
    Ok(())
}

/// Amount patterns are dollars. Rules saved before that were compared with cents, and the
/// ones that could match anything (all digits, or any regex) still are. A leading '$' marks
/// a dollar pattern: no cents pattern that matched anything starts with one.
fn is_cents_pattern(match_type: &str, pattern: &str) -> bool {
    if match_type == "regex" {
        !pattern.starts_with('$')
    } else {
        pattern.chars().all(|c| c.is_ascii_digit())
    }
}

/// "$1,200.50" -> "1200.50". None when the text is not a number of dollars.
fn parse_dollars(pattern: &str) -> Option<String> {
    let text = pattern.trim();
    let text = text.strip_prefix('$').unwrap_or(text).trim_start();
    // Commas only as thousands separators, so "12,50" is not read as 1250.
    let number = Regex::new(r"^([0-9]{1,3}(,[0-9]{3})+|[0-9]*)(\.[0-9]{0,2})?$").unwrap();
    (number.is_match(text) && text.contains(|c: char| c.is_ascii_digit()))
        .then(|| text.replace(',', ""))
}

/// The text to compare a stored pattern as, and whether the amount is compared in dollars.
/// None means the rule cannot match anything.
fn effective_pattern(match_field: &str, match_type: &str, pattern: &str) -> Option<(String, bool)> {
    if match_field != "amount" || is_cents_pattern(match_type, pattern) {
        return Some((pattern.to_string(), false));
    }
    if match_type == "regex" {
        return Some((pattern[1..].to_string(), true));
    }
    let number = parse_dollars(pattern)?;
    if match_type != "exact" {
        return Some((number, true));
    }
    let (whole, cents) = number.split_once('.').unwrap_or((&number, ""));
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    Some((format!("{whole}.{cents:0<2}"), true))
}

/// What to store for a new or edited rule. A pattern the edit leaves alone is kept as it is,
/// so saving or toggling an older cents rule does not change what it matches.
fn pattern_to_store(
    existing: Option<&CategorizationRule>,
    match_field: &str,
    match_type: &str,
    pattern: &str,
) -> AppResult<String> {
    let unchanged = existing.is_some_and(|r| {
        r.match_field == match_field && r.match_type == match_type && r.pattern == pattern
    });
    if unchanged {
        return Ok(pattern.to_string());
    }
    let is_amount = match_field == "amount";
    if match_type == "regex" {
        let body = if is_amount { pattern.strip_prefix('$').unwrap_or(pattern) } else { pattern };
        validate_regex_pattern(body)?;
        return Ok(if is_amount { format!("${body}") } else { body.to_string() });
    }
    if !is_amount {
        return Ok(pattern.to_string());
    }
    parse_dollars(pattern).map(|number| format!("${number}")).ok_or_else(|| {
        AppError::Validation("Amount pattern must be a number, like 12, 12.00 or $1,200.50".into())
    })
}

/// A rule with its regex pre-compiled (if applicable) for efficient batch matching.
struct CompiledRule {
    rule: CategorizationRule,
    compiled_regex: Option<Regex>,
    pattern_lower: String,
    dollars: bool,
}

impl CompiledRule {
    fn from_rules(rules: &[CategorizationRule]) -> Vec<CompiledRule> {
        rules
            .iter()
            .filter_map(|r| {
                let (pattern, dollars) = effective_pattern(&r.match_field, &r.match_type, &r.pattern)?;
                let compiled_regex = if r.match_type == "regex" {
                    Regex::new(&format!("(?i){}", pattern)).ok()
                } else {
                    None
                };
                Some(CompiledRule {
                    rule: r.clone(),
                    compiled_regex,
                    pattern_lower: pattern.to_lowercase(),
                    dollars,
                })
            })
            .collect()
    }

    fn matches(&self, value: &str) -> bool {
        let value_lower = value.to_lowercase();
        match self.rule.match_type.as_str() {
            "contains" => value_lower.contains(&self.pattern_lower),
            "starts_with" => value_lower.starts_with(&self.pattern_lower),
            "ends_with" => value_lower.ends_with(&self.pattern_lower),
            "exact" => value_lower == self.pattern_lower,
            "regex" => self.compiled_regex.as_ref().map_or(false, |re| re.is_match(value)),
            _ => false,
        }
    }
}

fn matches_value(value: &str, match_type: &str, pattern: &str) -> bool {
    let value_lower = value.to_lowercase();
    let pattern_lower = pattern.to_lowercase();
    match match_type {
        "contains" => value_lower.contains(&pattern_lower),
        "starts_with" => value_lower.starts_with(&pattern_lower),
        "ends_with" => value_lower.ends_with(&pattern_lower),
        "exact" => value_lower == pattern_lower,
        "regex" => {
            let pattern_ci = format!("(?i){}", pattern);
            Regex::new(&pattern_ci).map_or(false, |re| re.is_match(value))
        }
        _ => false,
    }
}

fn get_field_value(payee: &str, description: &str, amount: i64, match_field: &str, dollars: bool) -> String {
    match match_field {
        "payee" => payee.to_string(),
        "description" => description.to_string(),
        "amount" if dollars => format!("{}.{:02}", amount.unsigned_abs() / 100, amount.unsigned_abs() % 100),
        "amount" => amount.abs().to_string(),
        _ => String::new(),
    }
}

#[tauri::command]
pub fn create_rule(
    input: CreateRuleInput,
    state: State<DbState>,
) -> AppResult<CategorizationRule> {
    validate_match_field(&input.match_field)?;
    validate_match_type(&input.match_type)?;
    if input.name.trim().is_empty() {
        return Err(AppError::Validation("Rule name cannot be empty".into()));
    }
    if input.pattern.trim().is_empty() {
        return Err(AppError::Validation("Pattern cannot be empty".into()));
    }
    let pattern = pattern_to_store(None, &input.match_field, &input.match_type, &input.pattern)?;

    let conn = state.write_conn.lock().unwrap();
    let id = Uuid::new_v4().to_string();
    let now = now_utc();

    // Auto-assign priority: max existing + 1
    let max_priority: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(priority), -1) FROM categorization_rules",
            [],
            |row| row.get(0),
        )
        .unwrap_or(-1);
    let priority = max_priority + 1;

    conn.execute(
        "INSERT INTO categorization_rules (id, name, match_field, match_type, pattern, category_id, priority, is_active, apply_count, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 0, ?8, ?9)",
        params![
            id,
            input.name.trim(),
            input.match_field,
            input.match_type,
            pattern,
            input.category_id,
            priority,
            now,
            now,
        ],
    )?;

    Ok(CategorizationRule {
        id,
        name: input.name.trim().to_string(),
        match_field: input.match_field,
        match_type: input.match_type,
        pattern,
        category_id: input.category_id,
        priority,
        is_active: true,
        apply_count: 0,
        created_at: now.clone(),
        updated_at: now,
    })
}

#[tauri::command]
pub fn get_all_rules(state: State<DbState>) -> AppResult<Vec<CategorizationRule>> {
    let conn = state.read_conn.lock().unwrap();
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM categorization_rules ORDER BY priority ASC",
        RULE_COLS
    ))?;
    let rules = stmt
        .query_map([], |row| row_to_rule(row))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rules)
}

#[tauri::command]
pub fn update_rule(
    id: String,
    input: UpdateRuleInput,
    state: State<DbState>,
) -> AppResult<CategorizationRule> {
    if let Some(ref f) = input.match_field {
        validate_match_field(f)?;
    }
    if let Some(ref mt) = input.match_type {
        validate_match_type(mt)?;
    }

    let conn = state.write_conn.lock().unwrap();
    let now = now_utc();

    // Fetch existing
    let existing = conn.query_row(
        &format!("SELECT {} FROM categorization_rules WHERE id = ?1", RULE_COLS),
        params![id],
        |row| row_to_rule(row),
    ).map_err(|_| AppError::NotFound(format!("Rule {} not found", id)))?;

    let match_field = input.match_field.unwrap_or_else(|| existing.match_field.clone());
    let match_type = input.match_type.unwrap_or_else(|| existing.match_type.clone());
    let pattern = input.pattern.unwrap_or_else(|| existing.pattern.clone());
    let pattern = pattern_to_store(Some(&existing), &match_field, &match_type, &pattern)?;
    let name = input.name.unwrap_or(existing.name);
    let category_id = input.category_id.unwrap_or(existing.category_id);
    let is_active = input.is_active.unwrap_or(existing.is_active);

    conn.execute(
        "UPDATE categorization_rules SET name=?1, match_field=?2, match_type=?3, pattern=?4, category_id=?5, is_active=?6, updated_at=?7 WHERE id=?8",
        params![name, match_field, match_type, pattern, category_id, is_active as i64, now, id],
    )?;

    Ok(CategorizationRule {
        id,
        name,
        match_field,
        match_type,
        pattern,
        category_id,
        priority: existing.priority,
        is_active,
        apply_count: existing.apply_count,
        created_at: existing.created_at,
        updated_at: now,
    })
}

#[tauri::command]
pub fn delete_rule(id: String, state: State<DbState>) -> AppResult<()> {
    let conn = state.write_conn.lock().unwrap();
    let affected = conn.execute("DELETE FROM categorization_rules WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(AppError::NotFound(format!("Rule {} not found", id)));
    }
    Ok(())
}

#[tauri::command]
pub fn reorder_rules(ids: Vec<String>, state: State<DbState>) -> AppResult<()> {
    let conn = state.write_conn.lock().unwrap();
    reorder_rules_inner(&conn, &ids)
}

pub(crate) fn reorder_rules_inner(conn: &rusqlite::Connection, ids: &[String]) -> AppResult<()> {
    let now = now_utc();
    let tx = conn.unchecked_transaction()?;
    for (i, id) in ids.iter().enumerate() {
        tx.execute(
            "UPDATE categorization_rules SET priority = ?1, updated_at = ?2 WHERE id = ?3",
            params![i as i64, now, id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Shared helper: match transactions against compiled rules, update categories and apply counts.
/// Wraps all updates in a transaction for atomicity.
fn apply_rules_to_rows(
    conn: &rusqlite::Connection,
    txns: &[(String, String, String, i64)],
    compiled_rules: &[CompiledRule],
) -> AppResult<i64> {
    if txns.is_empty() || compiled_rules.is_empty() {
        return Ok(0);
    }

    let now = now_utc();
    let mut updated = 0i64;
    let mut rule_apply_counts: std::collections::HashMap<String, i64> = std::collections::HashMap::new();

    let tx = conn.unchecked_transaction()?;

    for (tx_id, payee, description, amount) in txns {
        for cr in compiled_rules {
            let value = get_field_value(payee, description, *amount, &cr.rule.match_field, cr.dollars);
            if cr.matches(&value) {
                tx.execute(
                    "UPDATE transactions SET category_id = ?1, updated_at = ?2 WHERE id = ?3",
                    params![cr.rule.category_id, now, tx_id],
                )?;
                *rule_apply_counts.entry(cr.rule.id.clone()).or_insert(0) += 1;
                updated += 1;
                break;
            }
        }
    }

    // Batch update apply_count for each rule
    for (rule_id, count) in &rule_apply_counts {
        tx.execute(
            "UPDATE categorization_rules SET apply_count = apply_count + ?1, updated_at = ?2 WHERE id = ?3",
            params![count, now, rule_id],
        )?;
    }

    tx.commit()?;
    Ok(updated)
}

fn load_active_rules(conn: &rusqlite::Connection) -> AppResult<Vec<CategorizationRule>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM categorization_rules WHERE is_active = 1 ORDER BY priority ASC",
        RULE_COLS
    ))?;
    let rules = stmt
        .query_map([], |row| row_to_rule(row))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rules)
}

#[tauri::command]
pub fn apply_rules_to_uncategorized(state: State<DbState>) -> AppResult<i64> {
    let conn = state.write_conn.lock().unwrap();

    let rules = load_active_rules(&conn)?;
    if rules.is_empty() {
        return Ok(0);
    }
    let compiled = CompiledRule::from_rules(&rules);

    // Batch-fetch uncategorized transactions
    let mut tx_stmt = conn.prepare(
        "SELECT id, payee, description, amount FROM transactions WHERE category_id IS NULL AND kind != 'transfer' AND is_split = 0"
    )?;
    let txns: Vec<(String, String, String, i64)> = tx_stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    apply_rules_to_rows(&conn, &txns, &compiled)
}

#[tauri::command]
pub fn test_rule(
    match_field: String,
    match_type: String,
    pattern: String,
    state: State<DbState>,
) -> AppResult<Vec<RuleTestResult>> {
    validate_match_field(&match_field)?;
    validate_match_type(&match_type)?;
    let conn = state.read_conn.lock().unwrap();
    test_rule_inner(&conn, &match_field, &match_type, &pattern)
}

fn test_rule_inner(
    conn: &rusqlite::Connection,
    match_field: &str,
    match_type: &str,
    pattern: &str,
) -> AppResult<Vec<RuleTestResult>> {
    let Some((pattern, dollars)) = effective_pattern(match_field, match_type, pattern) else {
        return Ok(Vec::new());
    };
    if match_type == "regex" {
        validate_regex_pattern(&pattern)?;
    }

    let mut stmt = conn.prepare(
        "SELECT id, date, payee, description, amount FROM transactions ORDER BY date DESC LIMIT 500"
    )?;
    let txns: Vec<(String, String, String, String, i64)> = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut results = Vec::new();
    for (id, date, payee, description, amount) in txns {
        let value = get_field_value(&payee, &description, amount, match_field, dollars);
        if matches_value(&value, match_type, &pattern) {
            results.push(RuleTestResult {
                transaction_id: id,
                date,
                payee: payee.clone(),
                description: description.clone(),
                amount,
                matched_field_value: value,
            });
            if results.len() >= 20 {
                break;
            }
        }
    }

    Ok(results)
}

/// Apply rules to a specific list of transaction IDs (used after import).
/// Batch-fetches transactions instead of N+1 individual queries.
pub fn apply_rules_to_transactions(
    conn: &rusqlite::Connection,
    transaction_ids: &[String],
) -> AppResult<i64> {
    if transaction_ids.is_empty() {
        return Ok(0);
    }

    let rules = load_active_rules(conn)?;
    if rules.is_empty() {
        return Ok(0);
    }
    let compiled = CompiledRule::from_rules(&rules);

    // Batch-fetch transactions by IDs (only uncategorized)
    let placeholders: Vec<String> = (1..=transaction_ids.len()).map(|i| format!("?{}", i)).collect();
    let sql = format!(
        "SELECT id, payee, description, amount FROM transactions WHERE id IN ({}) AND category_id IS NULL AND kind != 'transfer' AND is_split = 0",
        placeholders.join(", ")
    );
    let mut stmt = conn.prepare(&sql)?;
    let id_params: Vec<&dyn rusqlite::types::ToSql> = transaction_ids
        .iter()
        .map(|id| id as &dyn rusqlite::types::ToSql)
        .collect();
    let txns: Vec<(String, String, String, i64)> = stmt
        .query_map(id_params.as_slice(), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    apply_rules_to_rows(conn, &txns, &compiled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::{run_migrations, seed_test_data};
    use rusqlite::Connection;

    #[test]
    fn failed_reorder_leaves_autocommit() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_test_data(&conn).unwrap();
        let category_id: String = conn
            .query_row("SELECT id FROM categories LIMIT 1", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "INSERT INTO categorization_rules
             (id, name, match_field, match_type, pattern, category_id, created_at, updated_at)
             VALUES ('r1', 'r', 'payee', 'contains', 'x', ?1, 't', 't')",
            [&category_id],
        )
        .unwrap();
        // Force the priority update to fail after the transaction has begun.
        conn.execute_batch(
            "CREATE TRIGGER fail_reorder BEFORE UPDATE ON categorization_rules
             BEGIN SELECT RAISE(ABORT, 'forced failure'); END;",
        )
        .unwrap();

        let result = reorder_rules_inner(&conn, &["r1".to_string()]);
        assert!(result.is_err());
        assert!(conn.is_autocommit());
    }

    #[test]
    fn rules_skip_transfers() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_test_data(&conn).unwrap();
        let category_id: String = conn
            .query_row("SELECT id FROM categories LIMIT 1", [], |r| r.get(0))
            .unwrap();
        let account_id: String = conn
            .query_row("SELECT id FROM accounts LIMIT 1", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "INSERT INTO categorization_rules
             (id, name, match_field, match_type, pattern, category_id, created_at, updated_at)
             VALUES ('r1', 'r', 'payee', 'contains', 'zzmatch', ?1, 't', 't')",
            [&category_id],
        )
        .unwrap();
        for (id, kind, is_split) in [
            ("t_expense", "expense", 0),
            ("t_transfer", "transfer", 0),
            ("t_split", "expense", 1),
        ] {
            conn.execute(
                "INSERT INTO transactions
                 (id, account_id, date, amount, kind, payee, is_split, created_at, updated_at)
                 VALUES (?1, ?2, '2024-01-01', 100, ?3, 'zzmatch', ?4, 't', 't')",
                params![id, account_id, kind, is_split],
            )
            .unwrap();
        }
        let ids: Vec<String> = ["t_expense", "t_transfer", "t_split"]
            .iter()
            .map(|s| s.to_string())
            .collect();

        let updated = apply_rules_to_transactions(&conn, &ids).unwrap();
        assert_eq!(updated, 1);

        let cat = |id: &str| -> Option<String> {
            conn.query_row("SELECT category_id FROM transactions WHERE id = ?1", [id], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(cat("t_expense"), Some(category_id));
        assert_eq!(cat("t_transfer"), None);
        assert_eq!(cat("t_split"), None);
    }

    #[test]
    fn test_matches_contains() {
        assert!(matches_value("NETFLIX SUBSCRIPTION", "contains", "netflix"));
        assert!(matches_value("netflix sub", "contains", "NETFLIX"));
        assert!(!matches_value("HULU", "contains", "netflix"));
    }

    #[test]
    fn test_matches_starts_with() {
        assert!(matches_value("NETFLIX SUBSCRIPTION", "starts_with", "netflix"));
        assert!(!matches_value("MY NETFLIX", "starts_with", "netflix"));
    }

    #[test]
    fn test_matches_ends_with() {
        assert!(matches_value("PAY NETFLIX", "ends_with", "netflix"));
        assert!(!matches_value("NETFLIX SUB", "ends_with", "netflix"));
    }

    #[test]
    fn test_matches_exact() {
        assert!(matches_value("Netflix", "exact", "netflix"));
        assert!(!matches_value("Netflix Sub", "exact", "netflix"));
    }

    #[test]
    fn test_matches_regex() {
        assert!(matches_value("NETFLIX 12345", "regex", r"netflix\s+\d+"));
        assert!(!matches_value("HULU 12345", "regex", r"netflix\s+\d+"));
    }

    #[test]
    fn test_matches_invalid_regex_returns_false() {
        assert!(!matches_value("test", "regex", r"[invalid"));
    }

    #[test]
    fn test_get_field_value() {
        assert_eq!(get_field_value("payee1", "desc1", -5000, "payee", false), "payee1");
        assert_eq!(get_field_value("payee1", "desc1", -5000, "description", false), "desc1");
        assert_eq!(get_field_value("payee1", "desc1", -5000, "amount", false), "5000");
        assert_eq!(get_field_value("payee1", "desc1", -5000, "amount", true), "50.00");
        assert_eq!(get_field_value("payee1", "desc1", 5, "amount", true), "0.05");
    }

    /// Whether a stored amount rule matches a purchase of `cents`, in preview and on import.
    fn amount_rule_matches(match_type: &str, pattern: &str, cents: i64) -> bool {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_test_data(&conn).unwrap();
        conn.execute("DELETE FROM transactions", []).unwrap();
        conn.execute(
            "INSERT INTO categorization_rules
             (id, name, match_field, match_type, pattern, category_id, created_at, updated_at)
             VALUES ('r1', 'r', 'amount', ?1, ?2, (SELECT id FROM categories LIMIT 1), 't', 't')",
            params![match_type, pattern],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_id, date, amount, kind, payee, created_at, updated_at)
             VALUES ('t1', (SELECT id FROM accounts LIMIT 1), '2024-01-01', ?1, 'expense', 'x', 't', 't')",
            [cents],
        )
        .unwrap();

        let previewed = !test_rule_inner(&conn, "amount", match_type, pattern).unwrap().is_empty();
        let applied = apply_rules_to_transactions(&conn, &["t1".to_string()]).unwrap() == 1;
        assert_eq!(previewed, applied, "{match_type} {pattern} {cents}");
        applied
    }

    fn store(match_type: &str, typed: &str) -> String {
        pattern_to_store(None, "amount", match_type, typed).unwrap()
    }

    #[test]
    fn amount_patterns_are_dollars_as_typed() {
        for typed in ["12", "12.00", "$12", "$ 12.00", " 012.0 "] {
            assert!(amount_rule_matches("exact", &store("exact", typed), 1200), "{typed}");
            assert!(amount_rule_matches("exact", &store("exact", typed), -1200), "{typed}");
            assert!(!amount_rule_matches("exact", &store("exact", typed), 12), "{typed}");
            assert!(!amount_rule_matches("exact", &store("exact", typed), 120000), "{typed}");
        }
        assert!(amount_rule_matches("exact", &store("exact", "$1,200.50"), 120050));
        assert!(amount_rule_matches("exact", &store("exact", ".5"), 50));

        assert!(amount_rule_matches("contains", &store("contains", "12"), 11250));
        assert!(!amount_rule_matches("contains", &store("contains", "12"), 100200));
        assert!(amount_rule_matches("starts_with", &store("starts_with", "$1,200"), 120099));
        assert!(!amount_rule_matches("starts_with", &store("starts_with", "12"), 512));
        assert!(amount_rule_matches("ends_with", &store("ends_with", ".99"), 499));
        assert!(!amount_rule_matches("ends_with", &store("ends_with", ".99"), 9900));
        assert!(amount_rule_matches("regex", &store("regex", r"^12\.\d\d$"), 1234));
        assert!(!amount_rule_matches("regex", &store("regex", r"^12\.\d\d$"), 121234));
    }

    #[test]
    fn older_amount_rules_keep_matching_cents() {
        assert!(amount_rule_matches("exact", "1200", 1200));
        assert!(!amount_rule_matches("exact", "1200", 120000));
        assert!(amount_rule_matches("contains", "99", 9900));
        assert!(amount_rule_matches("starts_with", "12", 1200));
        assert!(amount_rule_matches("ends_with", "00", 500));
        assert!(amount_rule_matches("regex", r"^12\d\d$", 1200));
    }

    #[test]
    fn older_amount_rules_that_could_not_match_are_read_as_dollars() {
        assert!(amount_rule_matches("exact", "12.00", 1200));
        assert!(amount_rule_matches("exact", "$1,200.50", 120050));
        assert!(!amount_rule_matches("contains", "1,2", 1200));
        assert!(!amount_rule_matches("exact", "twelve", 1200));
    }

    #[test]
    fn amount_pattern_must_be_a_number() {
        for typed in ["twelve", "$", ".", "12,50", "1.234", "-12", "12 usd"] {
            for match_type in ["contains", "starts_with", "ends_with", "exact"] {
                assert!(pattern_to_store(None, "amount", match_type, typed).is_err(), "{match_type} {typed}");
            }
        }
        assert!(pattern_to_store(None, "amount", "regex", "[invalid").is_err());
        assert_eq!(pattern_to_store(None, "payee", "exact", "12,50").unwrap(), "12,50");
    }

    #[test]
    fn saving_an_unchanged_pattern_keeps_what_it_matches() {
        let old = CategorizationRule {
            id: "r1".into(),
            name: "r".into(),
            match_field: "amount".into(),
            match_type: "exact".into(),
            pattern: "1200".into(),
            category_id: "c".into(),
            priority: 0,
            is_active: true,
            apply_count: 0,
            created_at: "t".into(),
            updated_at: "t".into(),
        };
        let save = |match_type, pattern| pattern_to_store(Some(&old), "amount", match_type, pattern).unwrap();
        assert_eq!(save("exact", "1200"), "1200");
        assert_eq!(save("exact", "12.00"), "$12.00");
        assert_eq!(save("contains", "1200"), "$1200");
    }

    #[test]
    fn test_validate_match_field() {
        assert!(validate_match_field("payee").is_ok());
        assert!(validate_match_field("description").is_ok());
        assert!(validate_match_field("amount").is_ok());
        assert!(validate_match_field("invalid").is_err());
    }

    #[test]
    fn test_validate_match_type() {
        assert!(validate_match_type("contains").is_ok());
        assert!(validate_match_type("starts_with").is_ok());
        assert!(validate_match_type("ends_with").is_ok());
        assert!(validate_match_type("exact").is_ok());
        assert!(validate_match_type("regex").is_ok());
        assert!(validate_match_type("invalid").is_err());
    }

    #[test]
    fn test_validate_regex_pattern() {
        assert!(validate_regex_pattern(r"\d+").is_ok());
        assert!(validate_regex_pattern(r"[invalid").is_err());
    }
}
