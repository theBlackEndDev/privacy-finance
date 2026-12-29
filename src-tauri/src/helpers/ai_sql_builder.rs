use chrono::{Datelike, NaiveDate};

use crate::helpers::ai_entities::{end_of_month, prev_month};
use crate::models::ai_search::{DatePeriod, ExtractedEntities, IntentMatch, SearchIntent};

pub struct BuiltQuery {
    pub sql: String,
    pub params: Vec<String>,
}

/// `transactions` with each split transaction replaced by its split lines, counted the
/// way `SPENT_BY_CATEGORY_SQL` in commands/budget.rs does.
const LINES: &str = "(SELECT id, account_id, date, payee, description, kind, category_id, amount
                       FROM transactions WHERE is_split = 0
                      UNION ALL
                      SELECT p.id, p.account_id, p.date, p.payee, p.description, p.kind, ts.category_id, ts.amount
                       FROM transactions p JOIN transaction_splits ts ON ts.transaction_id = p.id
                       WHERE p.is_split = 1)";

pub fn build_query(intent_match: &IntentMatch) -> Vec<BuiltQuery> {
    let e = &intent_match.entities;
    let today = chrono::Local::now().date_naive();

    match intent_match.intent {
        SearchIntent::SpendingTotal | SearchIntent::SpendingByCategory | SearchIntent::CategoryDetail => {
            let (where_str, params) = filtered("t.kind = 'expense'", e, e.date_period.as_ref());

            let mut queries = vec![];

            // Main aggregate
            queries.push(BuiltQuery {
                sql: format!(
                    "SELECT COALESCE(SUM(ABS(t.amount)), 0) as total, COUNT(DISTINCT t.id) as count
                     FROM {LINES} t WHERE {}", where_str
                ),
                params: params.clone(),
            });

            // Top payees breakdown: (name, color, total), as `execute_breakdown` reads it
            queries.push(BuiltQuery {
                sql: format!(
                    "SELECT t.payee, NULL, SUM(ABS(t.amount)) as total
                     FROM {LINES} t WHERE {} AND t.payee != ''
                     GROUP BY t.payee ORDER BY total DESC LIMIT 5", where_str
                ),
                params: params.clone(),
            });

            // Category breakdown (for general spending or CategoryDetail)
            if e.category_id.is_none() {
                queries.push(BuiltQuery {
                    sql: format!(
                        "SELECT c.name, c.color, SUM(ABS(t.amount)) as total
                         FROM {LINES} t
                         LEFT JOIN categories c ON t.category_id = c.id
                         WHERE {} GROUP BY c.id ORDER BY total DESC LIMIT 10", where_str
                    ),
                    params: params.clone(),
                });
            }

            // Grand total for percentage calculation: same filters without the category
            if e.wants_percentage && e.category_id.is_some() {
                let all = ExtractedEntities { category_id: None, ..e.clone() };
                let (total_where, total_params) = filtered("t.kind = 'expense'", &all, e.date_period.as_ref());
                queries.push(BuiltQuery {
                    sql: format!("SELECT COALESCE(SUM(ABS(t.amount)), 0) FROM {LINES} t WHERE {total_where}"),
                    params: total_params,
                });
            }

            queries
        }

        SearchIntent::SpendingComparison => {
            let (current, previous) = comparison_periods(e, today);
            [current, previous]
                .iter()
                .map(|period| {
                    let (where_str, params) = filtered("t.kind = 'expense'", e, Some(period));
                    BuiltQuery {
                        sql: format!("SELECT COALESCE(SUM(ABS(t.amount)), 0) FROM {LINES} t WHERE {where_str}"),
                        params,
                    }
                })
                .collect()
        }

        SearchIntent::IncomeTotal => {
            let (where_str, params) = filtered("t.kind = 'income'", e, e.date_period.as_ref());
            vec![BuiltQuery {
                sql: format!(
                    "SELECT COALESCE(SUM(ABS(t.amount)), 0) as total, COUNT(DISTINCT t.id) as count
                     FROM {LINES} t WHERE {}", where_str
                ),
                params,
            }]
        }

        SearchIntent::BalanceCheck | SearchIntent::NetWorth => {
            let mut where_str = "a.is_archived = 0".to_string();
            let mut params = Vec::new();
            if let Some(ref account_id) = e.account_id {
                where_str.push_str(" AND a.id = ?1");
                params.push(account_id.clone());
            }
            vec![BuiltQuery {
                sql: format!(
                    "SELECT a.id, a.name, a.type,
                      a.opening_balance + COALESCE(
                        (SELECT SUM(CASE WHEN t.kind = 'income' THEN ABS(t.amount)
                                         WHEN t.kind = 'expense' THEN -ABS(t.amount)
                                         ELSE t.amount END)
                         FROM transactions t WHERE t.account_id = a.id), 0
                      ) as balance
                      FROM accounts a WHERE {where_str} ORDER BY a.sort_order"
                ),
                params,
            }]
        }

        // Budgets are not per account, so an account in the question is not applied.
        SearchIntent::BudgetStatus => {
            let month = e.date_period.as_ref()
                .and_then(|dp| parse_date(&dp.start_date))
                .unwrap_or(today);
            vec![BuiltQuery {
                sql: format!(
                    "SELECT c.name, c.color, bi.budgeted, COALESCE(s.spent, 0) as spent, bi.rollover_amount
                      FROM budget_items bi
                      JOIN categories c ON bi.category_id = c.id
                      JOIN budgets b ON bi.budget_id = b.id
                      LEFT JOIN (SELECT category_id, SUM(amount) AS spent FROM {LINES}
                                 WHERE kind = 'expense' AND date LIKE ?1
                                 GROUP BY category_id) s ON s.category_id = bi.category_id
                      WHERE b.year = ?2 AND b.month = ?3
                      ORDER BY spent DESC"
                ),
                params: vec![
                    month.format("%Y-%m%%").to_string(),
                    month.year().to_string(),
                    month.month().to_string(),
                ],
            }]
        }

        SearchIntent::TransactionSearch => {
            let (mut where_str, mut params) =
                filtered("t.kind != 'transfer'", e, e.date_period.as_ref());

            if let Some(ref merchant) = e.merchant {
                let stripped = crate::helpers::ai_entities::strip_punctuation(&merchant.to_lowercase());
                let idx = params.len() + 1;
                let idx2 = idx + 1;
                where_str.push_str(&format!(
                    " AND (LOWER(t.payee) LIKE ?{idx} OR LOWER(t.description) LIKE ?{idx} \
                     OR REPLACE(REPLACE(REPLACE(LOWER(t.payee), '''', ''), '.', ''), '-', '') LIKE ?{idx2})"
                ));
                params.push(format!("%{}%", merchant.to_lowercase()));
                params.push(format!("%{}%", stripped));
            }

            // HAVING, so that with a category the threshold applies to the amount shown.
            // The CAST matters: a bound string never compares as a number with an expression.
            let mut having = String::new();
            if let Some(threshold) = e.amount_threshold {
                let op = if e.amount_operator.as_deref() == Some("under") { "<" } else { ">" };
                params.push(threshold.to_string());
                having = format!("HAVING SUM(ABS(t.amount)) {op} CAST(?{} AS INTEGER)", params.len());
            }

            vec![BuiltQuery {
                sql: transaction_list_sql(e, &where_str, &having, "t.date DESC LIMIT 20"),
                params,
            }]
        }

        SearchIntent::TopMerchants => {
            let (where_str, params) =
                filtered("t.kind = 'expense' AND t.payee != ''", e, e.date_period.as_ref());
            vec![BuiltQuery {
                sql: format!(
                    "SELECT t.payee, NULL, SUM(ABS(t.amount)) as total
                     FROM {LINES} t WHERE {where_str} GROUP BY t.payee ORDER BY total DESC LIMIT 10"
                ),
                params,
            }]
        }

        SearchIntent::TopExpenses => {
            let (where_str, params) = filtered("t.kind = 'expense'", e, e.date_period.as_ref());
            vec![BuiltQuery {
                sql: transaction_list_sql(e, &where_str, "", "SUM(ABS(t.amount)) DESC LIMIT 10"),
                params,
            }]
        }

        SearchIntent::RecurringCheck => {
            let mut where_str = "is_active = 1 AND kind = 'expense'".to_string();
            let mut params = Vec::new();
            if let Some(ref account_id) = e.account_id {
                where_str.push_str(" AND account_id = ?1");
                params.push(account_id.clone());
            }
            vec![BuiltQuery {
                sql: format!(
                    "SELECT id, payee, amount, frequency, next_date
                      FROM recurring_transactions WHERE {where_str}
                      ORDER BY ABS(amount) DESC"
                ),
                params,
            }]
        }
    }
}

/// `base` plus the category, account and date filters that are set, on alias `t`.
fn filtered(base: &str, e: &ExtractedEntities, period: Option<&DatePeriod>) -> (String, Vec<String>) {
    let filters = [
        ("t.category_id =", e.category_id.as_ref()),
        ("t.account_id =", e.account_id.as_ref()),
        ("t.date >=", period.map(|p| &p.start_date)),
        ("t.date <=", period.map(|p| &p.end_date)),
    ];
    let mut where_str = base.to_string();
    let mut params = Vec::new();
    for (clause, value) in filters {
        if let Some(value) = value {
            params.push(value.clone());
            where_str.push_str(&format!(" AND {clause} ?{}", params.len()));
        }
    }
    (where_str, params)
}

/// One row per transaction. With a category filter the amount is the part in that category.
fn transaction_list_sql(e: &ExtractedEntities, where_str: &str, having: &str, order: &str) -> String {
    let source = if e.category_id.is_some() { LINES } else { "transactions" };
    format!(
        "SELECT t.id, t.date, t.payee, SUM(t.amount) as amount, t.kind, c.name as category_name
         FROM {source} t
         LEFT JOIN categories c ON t.category_id = c.id
         WHERE {where_str} GROUP BY t.id {having} ORDER BY {order}"
    )
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

fn period(start: NaiveDate, end: NaiveDate, label: String) -> DatePeriod {
    DatePeriod {
        start_date: start.format("%Y-%m-%d").to_string(),
        end_date: end.format("%Y-%m-%d").to_string(),
        label,
    }
}

fn month_period(year: i32, month: u32, label: Option<&str>) -> Option<DatePeriod> {
    let start = NaiveDate::from_ymd_opt(year, month, 1)?;
    let label = label.map(str::to_string)
        .unwrap_or_else(|| start.format("%B %Y").to_string());
    Some(period(start, end_of_month(year, month)?, label))
}

/// The two periods a comparison covers, in the order the user gave them. Missing ones
/// default to this month, and to the month (or year) before the first period.
pub fn comparison_periods(e: &ExtractedEntities, today: NaiveDate) -> (DatePeriod, DatePeriod) {
    let current = e.date_period.clone()
        .or_else(|| month_period(today.year(), today.month(), Some("This month")))
        .unwrap_or_default();

    let previous = e.comparison_period.clone()
        .or_else(|| {
            let start = parse_date(&current.start_date).unwrap_or(today);
            if current.label == start.year().to_string() {
                let y = start.year() - 1;
                return Some(period(
                    NaiveDate::from_ymd_opt(y, 1, 1)?,
                    NaiveDate::from_ymd_opt(y, 12, 31)?,
                    y.to_string(),
                ));
            }
            let (y, m) = prev_month(start.year(), start.month());
            month_period(y, m, (current.label == "This month").then_some("Last month"))
        })
        .unwrap_or_default();

    (current, previous)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::run_migrations;
    use crate::helpers::ai_entities::extract_entities;
    use crate::helpers::ai_result_formatter::execute_and_format;
    use crate::helpers::ai_templates::detect_intent;
    use crate::models::ai_search::{CardData, TransactionItem};
    use chrono::Local;
    use rusqlite::{params, Connection};

    /// Migrated database with the default categories and two accounts.
    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        for (id, name) in [("chk", "Checking"), ("visa", "Visa Card")] {
            conn.execute(
                "INSERT INTO accounts (id, name, type, created_at, updated_at) VALUES (?1, ?2, 'checking', '', '')",
                [id, name],
            ).unwrap();
        }
        conn
    }

    fn cat(conn: &Connection, name: &str) -> String {
        conn.query_row("SELECT id FROM categories WHERE name = ?1", [name], |r| r.get(0)).unwrap()
    }

    fn tx(conn: &Connection, id: &str, account: &str, date: &str, amount: i64, kind: &str, category: Option<&str>, payee: &str) {
        let category = category.map(|c| cat(conn, c));
        conn.execute(
            "INSERT INTO transactions (id, account_id, date, amount, kind, category_id, payee, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, '', '')",
            params![id, account, date, amount, kind, category, payee],
        ).unwrap();
    }

    fn split(conn: &Connection, parent: &str, parts: &[(&str, i64)]) {
        conn.execute("UPDATE transactions SET is_split = 1, category_id = NULL WHERE id = ?1", [parent]).unwrap();
        for (i, (category, amount)) in parts.iter().enumerate() {
            conn.execute(
                "INSERT INTO transaction_splits (id, transaction_id, category_id, amount, created_at)
                 VALUES (?1, ?2, ?3, ?4, '')",
                params![format!("{parent}-{i}"), parent, cat(conn, category), amount],
            ).unwrap();
        }
    }

    fn today() -> String {
        Local::now().format("%Y-%m-%d").to_string()
    }

    /// Question → entities → template → SQL → card, as `ai_search` does it.
    fn ask(conn: &Connection, question: &str) -> (CardData, String) {
        let entities = extract_entities(question, conn);
        let (im, _) = detect_intent(question, &entities).unwrap_or_else(|| panic!("no template: {question}"));
        run(conn, &im)
    }

    fn run(conn: &Connection, im: &IntentMatch) -> (CardData, String) {
        execute_and_format(&build_query(im), im, conn).unwrap()
    }

    fn intent(intent: SearchIntent, entities: ExtractedEntities) -> IntentMatch {
        IntentMatch { intent, confidence: 1.0, entities }
    }

    fn category(conn: &Connection, name: &str) -> ExtractedEntities {
        ExtractedEntities {
            category_id: Some(cat(conn, name)),
            category_name: Some(name.to_string()),
            ..Default::default()
        }
    }

    fn breakdown(card: CardData) -> Vec<(String, i64)> {
        match card {
            CardData::Breakdown { items, .. } => items.into_iter().map(|i| (i.name, i.amount)).collect(),
            other => panic!("not a breakdown: {other:?}"),
        }
    }

    fn list(card: CardData) -> (Vec<TransactionItem>, i64) {
        match card {
            CardData::TransactionList { transactions, total, .. } => (transactions, total),
            other => panic!("not a list: {other:?}"),
        }
    }

    fn total(card: CardData) -> (i64, i64) {
        match card {
            CardData::Total { amount, count, .. } => (amount, count),
            other => panic!("not a total: {other:?}"),
        }
    }

    #[test]
    fn budget_status_uses_budgeted_rollover_and_splits() {
        let conn = db();
        let now = Local::now().date_naive();
        conn.execute(
            "INSERT INTO budgets (id, year, month, created_at, updated_at) VALUES ('b', ?1, ?2, '', '')",
            params![now.year(), now.month()],
        ).unwrap();
        for (i, (name, budgeted, rollover)) in [("Food", 10_000, 5_000), ("Shopping", 1_000, 0)].iter().enumerate() {
            conn.execute(
                "INSERT INTO budget_items (id, budget_id, category_id, budgeted, rollover_amount, created_at, updated_at)
                 VALUES (?1, 'b', ?2, ?3, ?4, '', '')",
                params![i.to_string(), cat(&conn, name), budgeted, rollover],
            ).unwrap();
        }
        tx(&conn, "1", "chk", &today(), 9_000, "expense", Some("Food"), "A");
        tx(&conn, "2", "chk", &today(), 5_000, "expense", None, "B");
        split(&conn, "2", &[("Food", 3_000), ("Shopping", 2_000)]);

        let (card, text) = ask(&conn, "am i over budget");
        let CardData::BudgetStatus { items, .. } = card else { panic!("not budget") };
        let rows: Vec<_> = items.iter()
            .map(|i| (i.category_name.as_str(), i.budgeted, i.spent, i.available))
            .collect();
        assert_eq!(rows, [("Food", 10_000, 12_000, 3_000), ("Shopping", 1_000, 2_000, -1_000)]);
        assert_eq!(text, "Over budget on: Shopping (this month)");
    }

    #[test]
    fn budget_status_without_budget_says_so() {
        let (_, text) = ask(&db(), "am i over budget");
        assert_eq!(text, "No budget set for this month");
    }

    #[test]
    fn budget_status_survives_a_bad_date() {
        let conn = db();
        let bad = DatePeriod { start_date: "é".into(), end_date: "é".into(), label: "x".into() };
        let im = intent(SearchIntent::BudgetStatus, ExtractedEntities { date_period: Some(bad), ..Default::default() });
        run(&conn, &im);
    }

    #[test]
    fn category_detail_lists_payees() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 3_000, "expense", Some("Food"), "Aldi");
        tx(&conn, "2", "chk", "2026-01-02", 1_000, "expense", Some("Food"), "Lidl");
        let mut e = category(&conn, "Food");
        let expected = [("Aldi".to_string(), 3_000), ("Lidl".to_string(), 1_000)];
        assert_eq!(breakdown(run(&conn, &intent(SearchIntent::CategoryDetail, e.clone())).0), expected);
        // The extra grand-total query must not be mistaken for the breakdown.
        e.wants_percentage = true;
        assert_eq!(breakdown(run(&conn, &intent(SearchIntent::CategoryDetail, e)).0), expected);
    }

    #[test]
    fn total_card_has_top_items() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 3_000, "expense", Some("Food"), "Aldi");
        let (card, _) = run(&conn, &intent(SearchIntent::SpendingTotal, Default::default()));
        let CardData::Total { top_items, .. } = card else { panic!("not total") };
        assert_eq!(top_items.len(), 1);
        assert_eq!((top_items[0].name.as_str(), top_items[0].amount), ("Aldi", 3_000));
    }

    #[test]
    fn row_errors_are_propagated() {
        let conn = db();
        let bad = [BuiltQuery { sql: "SELECT 'name', 'not', 'a number'".into(), params: vec![] }];
        let im = intent(SearchIntent::TopMerchants, Default::default());
        assert!(execute_and_format(&bad, &im, &conn).is_err());
        let im = intent(SearchIntent::TransactionSearch, Default::default());
        assert!(execute_and_format(&bad, &im, &conn).is_err());
    }

    #[test]
    fn percentage_without_category_is_not_an_error() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 3_000, "expense", Some("Food"), "Aldi");
        let e = ExtractedEntities { wants_percentage: true, ..Default::default() };
        assert_eq!(total(run(&conn, &intent(SearchIntent::SpendingTotal, e)).0), (3_000, 1));
    }

    #[test]
    fn transaction_search_skips_transfers_and_keeps_income_apart() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 3_000, "expense", None, "Acme");
        tx(&conn, "2", "chk", "2026-01-02", 9_000, "income", None, "Acme");
        tx(&conn, "3", "chk", "2026-01-03", -4_000, "transfer", None, "Acme");
        let e = ExtractedEntities { merchant: Some("Acme".into()), ..Default::default() };
        let (card, text) = run(&conn, &intent(SearchIntent::TransactionSearch, e));
        let (rows, sum) = list(card);
        assert_eq!(rows.len(), 2);
        assert_eq!(sum, 3_000);
        assert_eq!(text, "2 transactions: $30.00 spent, $90.00 received");
    }

    #[test]
    fn amount_threshold_filters_numerically() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 1_999, "expense", None, "Aldi");
        tx(&conn, "2", "chk", "2026-01-02", 30_000, "expense", None, "Costco");
        let ids = |q| list(ask(&conn, q).0).0.into_iter().map(|t| t.id).collect::<Vec<_>>();
        assert_eq!(ids("show me transactions over $200"), ["2"]);
        assert_eq!(ids("show me transactions under $200"), ["1"]);
    }

    #[test]
    fn comparison_months_come_from_the_calendar() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let (current, previous) = comparison_periods(&Default::default(), day(2026, 3, 31));
        assert_eq!((current.start_date.as_str(), current.end_date.as_str()), ("2026-03-01", "2026-03-31"));
        assert_eq!((previous.start_date.as_str(), previous.end_date.as_str()), ("2026-02-01", "2026-02-28"));
        let (_, previous) = comparison_periods(&Default::default(), day(2026, 1, 15));
        assert_eq!(previous.start_date, "2025-12-01");
    }

    #[test]
    fn comparison_keeps_typed_order() {
        let conn = db();
        let labels = |q: &str| {
            let e = extract_entities(q, &conn);
            let (a, b) = comparison_periods(&e, Local::now().date_naive());
            (a.label, b.label)
        };
        let both = |a: &str, b: &str| (a.to_string(), b.to_string());
        let (a, b) = labels("compare january vs february");
        assert!(a.starts_with("January ") && b.starts_with("February "), "{a} / {b}");
        let (a, b) = labels("compare february vs january");
        assert!(a.starts_with("February ") && b.starts_with("January "), "{a} / {b}");
        assert_eq!(labels("compare last month vs this month"), both("Last month", "This month"));
        assert_eq!(labels("compare this month vs last month"), both("This month", "Last month"));
        assert_eq!(labels("compare spending to last month"), both("This month", "Last month"));
        assert_eq!(labels("did i spend more than last month"), both("This month", "Last month"));
        let year = Local::now().year();
        assert_eq!(labels("did i spend more than last year"), both(&year.to_string(), &(year - 1).to_string()));
    }

    #[test]
    fn comparison_respects_category_and_shows_the_drop() {
        let conn = db();
        let (current, previous) = comparison_periods(&Default::default(), Local::now().date_naive());
        tx(&conn, "1", "chk", &current.start_date, 1_000, "expense", Some("Food"), "A");
        tx(&conn, "2", "chk", &previous.start_date, 6_000, "expense", Some("Food"), "A");
        tx(&conn, "3", "chk", &current.start_date, 70_000, "expense", Some("Housing"), "Rent");
        let (_, text) = ask(&conn, "compare food this month vs last month");
        assert_eq!(text, "This month: $10.00 | Last month: $60.00 | -$50.00 (-83.3%)");
    }

    #[test]
    fn recurring_is_expenses_only_per_month() {
        let conn = db();
        let rows = [
            ("w", 1_200, "expense", "weekly"),    // 5200
            ("b", 1_200, "expense", "biweekly"),  // 2600
            ("m", 1_000, "expense", "monthly"),   // 1000
            ("q", 3_000, "expense", "quarterly"), // 1000
            ("y", 12_000, "expense", "yearly"),   // 1000
            ("d", 120, "expense", "daily"),       // 3650
            ("pay", 500_000, "income", "monthly"),
            ("move", 100_000, "transfer", "monthly"),
        ];
        for (id, amount, kind, frequency) in rows {
            conn.execute(
                "INSERT INTO recurring_transactions (id, account_id, payee, amount, kind, frequency, start_date, next_date, created_at, updated_at)
                 VALUES (?1, 'chk', ?1, ?2, ?3, ?4, '2026-01-01', '2026-01-01', '', '')",
                params![id, amount, kind, frequency],
            ).unwrap();
        }
        let (items, monthly) = list(ask(&conn, "what are my subscriptions").0);
        assert_eq!(items.len(), 6);
        assert_eq!(monthly, 14_450);
    }

    #[test]
    fn top_merchants_groups_by_payee_within_category() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 3_000, "expense", Some("Food"), "Aldi");
        tx(&conn, "2", "chk", "2026-01-02", 1_000, "expense", Some("Food"), "Aldi");
        tx(&conn, "3", "chk", "2026-01-03", 90_000, "expense", Some("Housing"), "Landlord");
        assert_eq!(
            breakdown(ask(&conn, "where does my money go").0),
            [("Landlord".to_string(), 90_000), ("Aldi".to_string(), 4_000)]
        );
        assert_eq!(breakdown(ask(&conn, "top merchants for food").0), [("Aldi".to_string(), 4_000)]);
    }

    #[test]
    fn by_category_questions_still_group_by_category() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 3_000, "expense", Some("Food"), "Aldi");
        assert_eq!(breakdown(ask(&conn, "show spending by category").0), [("Food".to_string(), 3_000)]);
    }

    #[test]
    fn category_questions_include_splits() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 1_000, "expense", Some("Food"), "Aldi");
        tx(&conn, "2", "chk", "2026-01-02", 50_000, "expense", None, "Costco");
        split(&conn, "2", &[("Food", 3_000), ("Food", 1_000), ("Shopping", 46_000)]);
        let e = category(&conn, "Food");

        let spent = run(&conn, &intent(SearchIntent::SpendingByCategory, e.clone())).0;
        assert_eq!(total(spent), (5_000, 2));

        let (rows, sum) = list(run(&conn, &intent(SearchIntent::TransactionSearch, e.clone())).0);
        assert_eq!(rows.iter().map(|t| (t.id.as_str(), t.amount)).collect::<Vec<_>>(), [("2", 4_000), ("1", 1_000)]);
        assert_eq!(sum, 5_000);

        let (rows, _) = list(run(&conn, &intent(SearchIntent::TopExpenses, e.clone())).0);
        assert_eq!(rows.iter().map(|t| t.amount).collect::<Vec<_>>(), [4_000, 1_000]);

        assert_eq!(
            breakdown(run(&conn, &intent(SearchIntent::TopMerchants, e)).0),
            [("Costco".to_string(), 4_000), ("Aldi".to_string(), 1_000)]
        );
    }

    #[test]
    fn income_respects_category() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 9_000, "income", Some("Freelance"), "A");
        tx(&conn, "2", "chk", "2026-01-02", 80_000, "income", Some("Salary"), "B");
        let e = category(&conn, "Freelance");
        assert_eq!(total(run(&conn, &intent(SearchIntent::IncomeTotal, e)).0), (9_000, 1));
    }

    #[test]
    fn recognized_account_filters_every_intent_that_has_accounts() {
        let conn = db();
        let now = today();
        tx(&conn, "1", "visa", &now, 1_000, "expense", Some("Food"), "Aldi");
        tx(&conn, "2", "chk", &now, 70_000, "expense", Some("Food"), "Lidl");
        tx(&conn, "3", "chk", &now, 90_000, "income", None, "Job");
        conn.execute(
            "INSERT INTO recurring_transactions (id, account_id, amount, kind, frequency, start_date, next_date, created_at, updated_at)
             VALUES ('r', 'chk', 500, 'expense', 'monthly', '', '', '', '')",
            [],
        ).unwrap();

        assert_eq!(total(ask(&conn, "how much did i spend on visa card").0), (1_000, 1));
        assert_eq!(total(ask(&conn, "how much did i earn on visa card").0), (0, 0));
        assert_eq!(list(ask(&conn, "show transactions on visa card").0).0.len(), 1);
        assert_eq!(list(ask(&conn, "biggest purchase on visa card").0).0.len(), 1);
        assert_eq!(breakdown(ask(&conn, "top merchants on visa card").0), [("Aldi".to_string(), 1_000)]);
        assert!(list(ask(&conn, "subscriptions on visa card").0).0.is_empty());
        let (card, _) = ask(&conn, "compare visa card this month vs last month");
        let CardData::Comparison { current_amount, .. } = card else { panic!("not comparison") };
        assert_eq!(current_amount, 1_000);
        let (card, _) = ask(&conn, "what is the balance of visa card");
        let CardData::AccountSummary { accounts, net_worth } = card else { panic!("not accounts") };
        assert_eq!((accounts.len(), net_worth), (1, -1_000));
    }
}
