use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::Connection;

use crate::error::AppResult;
use crate::helpers::ai_entities::{end_of_month, matching_values, prev_month};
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

pub fn build_query(intent_match: &IntentMatch, conn: &Connection) -> AppResult<Vec<BuiltQuery>> {
    let e = &intent_match.entities;
    let today = chrono::Local::now().date_naive();

    Ok(match intent_match.intent {
        SearchIntent::SpendingTotal | SearchIntent::SpendingByCategory | SearchIntent::CategoryDetail => {
            let (where_str, params) = filtered(conn, "t.kind = 'expense'", e, e.date_period.as_ref())?;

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

            // Grand total for percentage calculation: same filters without category and merchant
            if e.wants_percentage && (e.category_id.is_some() || e.merchant.is_some()) {
                let all = ExtractedEntities { category_id: None, merchant: None, ..e.clone() };
                let (total_where, total_params) =
                    filtered(conn, "t.kind = 'expense'", &all, e.date_period.as_ref())?;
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
                    let (where_str, params) = filtered(conn, "t.kind = 'expense'", e, Some(period))?;
                    Ok(BuiltQuery {
                        sql: format!("SELECT COALESCE(SUM(ABS(t.amount)), 0) FROM {LINES} t WHERE {where_str}"),
                        params,
                    })
                })
                .collect::<AppResult<_>>()?
        }

        SearchIntent::IncomeTotal => {
            let (where_str, params) = filtered(conn, "t.kind = 'income'", e, e.date_period.as_ref())?;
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
            let mut params = vec![
                month.format("%Y-%m%%").to_string(),
                month.year().to_string(),
                month.month().to_string(),
            ];
            let mut only_category = "";
            if let Some(ref category_id) = e.category_id {
                params.push(category_id.clone());
                only_category = "AND bi.category_id = ?4";
            }
            vec![BuiltQuery {
                sql: format!(
                    "SELECT c.name, c.color, bi.budgeted, COALESCE(s.spent, 0) as spent, bi.rollover_amount
                      FROM budget_items bi
                      JOIN categories c ON bi.category_id = c.id
                      JOIN budgets b ON bi.budget_id = b.id
                      LEFT JOIN (SELECT category_id, SUM(amount) AS spent FROM {LINES}
                                 WHERE kind = 'expense' AND date LIKE ?1
                                 GROUP BY category_id) s ON s.category_id = bi.category_id
                      WHERE b.year = ?2 AND b.month = ?3 {only_category}
                      ORDER BY spent DESC"
                ),
                params,
            }]
        }

        SearchIntent::TransactionSearch => {
            // A listed row may name the merchant in its description instead of its payee.
            let any_merchant = ExtractedEntities { merchant: None, ..e.clone() };
            let (mut where_str, mut params) =
                filtered(conn, "t.kind != 'transfer'", &any_merchant, e.date_period.as_ref())?;

            if let Some(ref merchant) = e.merchant {
                let mut either = Vec::new();
                for column in ["payee", "description"] {
                    params.push(serde_json::json!(matching_values(conn, column, merchant)?).to_string());
                    either.push(format!("t.{column} IN (SELECT value FROM json_each(?{}))", params.len()));
                }
                where_str.push_str(&format!(" AND ({})", either.join(" OR ")));
            }

            // HAVING, so that with a category the threshold applies to the amount shown.
            // The CAST matters: a bound string never compares as a number with an expression.
            let mut having = String::new();
            if let Some(threshold) = e.amount_threshold {
                let op = if e.amount_operator.as_deref() == Some("under") { "<" } else { ">" };
                params.push(threshold.to_string());
                having = format!("HAVING SUM(ABS(t.amount)) {op} CAST(?{} AS INTEGER)", params.len());
            }

            // The rows listed, then count and sum per kind over every match.
            let every = transaction_list_sql(e, &where_str, &having, "t.date");
            vec![
                BuiltQuery {
                    sql: transaction_list_sql(e, &where_str, &having, "t.date DESC LIMIT 20"),
                    params: params.clone(),
                },
                BuiltQuery {
                    sql: format!("SELECT kind, COUNT(*), SUM(ABS(amount)) FROM ({every}) GROUP BY kind"),
                    params,
                },
            ]
        }

        SearchIntent::TopMerchants => {
            let (where_str, params) =
                filtered(conn, "t.kind = 'expense' AND t.payee != ''", e, e.date_period.as_ref())?;
            vec![BuiltQuery {
                sql: format!(
                    "SELECT t.payee, NULL, SUM(ABS(t.amount)) as total
                     FROM {LINES} t WHERE {where_str} GROUP BY t.payee ORDER BY total DESC LIMIT 10"
                ),
                params,
            }]
        }

        SearchIntent::TopExpenses => {
            let (where_str, params) = filtered(conn, "t.kind = 'expense'", e, e.date_period.as_ref())?;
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
    })
}

/// `base` plus the category, account, date and merchant filters that are set, on alias `t`.
/// A merchant no payee matches leaves no rows.
fn filtered(
    conn: &Connection,
    base: &str,
    e: &ExtractedEntities,
    period: Option<&DatePeriod>,
) -> AppResult<(String, Vec<String>)> {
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
    if let Some(ref merchant) = e.merchant {
        params.push(serde_json::json!(matching_values(conn, "payee", merchant)?).to_string());
        where_str.push_str(&format!(" AND t.payee IN (SELECT value FROM json_each(?{}))", params.len()));
    }
    Ok((where_str, params))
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
/// default to this month, and to the week, month or year before the first period.
pub fn comparison_periods(e: &ExtractedEntities, today: NaiveDate) -> (DatePeriod, DatePeriod) {
    let current = e.date_period.clone()
        .or_else(|| month_period(today.year(), today.month(), Some("This month")))
        .unwrap_or_default();

    let previous = e.comparison_period.clone()
        .or_else(|| {
            let start = parse_date(&current.start_date).unwrap_or(today);
            if matches!(current.label.as_str(), "This week" | "Last week") {
                let from = start - Duration::days(7);
                let label = if current.label == "This week" {
                    "Last week".to_string()
                } else {
                    format!("Week of {}", from.format("%Y-%m-%d"))
                };
                return Some(period(from, start - Duration::days(1), label));
            }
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
        execute_and_format(&build_query(im, conn).unwrap(), im, conn).unwrap()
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

    /// Question → the answer's sentence, amount and count.
    fn spent(conn: &Connection, question: &str) -> (String, i64, i64) {
        let (card, text) = ask(conn, question);
        let (amount, count) = total(card);
        (text, amount, count)
    }

    fn merchants_db() -> Connection {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 1_599, "expense", Some("Subscriptions"), "Netflix");
        tx(&conn, "2", "chk", "2026-01-02", 4_000, "expense", Some("Food"), "Aldi");
        tx(&conn, "3", "chk", "2026-01-03", 500, "expense", Some("Shopping"), "Aldi");
        tx(&conn, "4", "visa", "2026-01-04", 90_000, "expense", Some("Housing"), "Landlord");
        conn
    }

    #[test]
    fn spending_at_a_payee_counts_only_that_payee() {
        let conn = merchants_db();
        for q in ["How much did I spend at Netflix?", "how much did i spend on netflix", "how much did i pay netflix"] {
            let (text, amount, count) = spent(&conn, q);
            assert_eq!((amount, count), (1_599, 1), "{q}");
            assert_eq!(text, "You spent $15.99 at Netflix (1 transactions)", "{q}");
        }
        assert_eq!(spent(&conn, "How much did I spend at Aldi?").1, 4_500);
        assert_eq!(spent(&conn, "how much did i spend on food at aldi").0, "You spent $40.00 on food at Aldi (1 transactions)");
        // without a merchant it is still the total
        assert_eq!(spent(&conn, "how much did i spend").1, 96_099);

        let e = extract_entities("how much did i spend at aldi", &conn);
        let (im, _) = detect_intent("how much did i spend at aldi", &e).unwrap();
        assert_eq!(crate::helpers::ai_result_formatter::describe_intent(&im), "Spending at Aldi");
    }

    #[test]
    fn spending_at_an_unknown_merchant_finds_nothing() {
        let conn = merchants_db();
        let (text, amount, count) = spent(&conn, "How much did I spend at Xyz?");
        assert_eq!((text.as_str(), amount, count), ("No spending found for Xyz", 0, 0));
        assert_eq!(
            spent(&conn, "how much did i spend at Uncle Bob's last month").0,
            "No spending found for Uncle Bob's last month"
        );
        assert_eq!(spent(&conn, "how much did i spend on food at Xyz").0, "No spending found for Xyz in Food");
        let (card, text) = ask(&conn, "compare spending at Xyz this month vs last month");
        assert!(matches!(card, CardData::Comparison { current_amount: 0, previous_amount: 0, .. }));
        assert!(text.starts_with("No spending found for Xyz in "), "{text}");
        // "at" that names no merchant
        for q in [
            "how much did i spend at all",
            "how much did i spend at the moment",
            "how much did i spend at restaurants",
            "how much did i spend at the grocery store",
        ] {
            assert_eq!(extract_entities(q, &conn).merchant, None, "{q}");
        }
    }

    #[test]
    fn part_of_a_payee_name_covers_every_such_payee() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 3_000, "expense", None, "Amazon Marketplace");
        tx(&conn, "2", "chk", "2026-01-02", 1_000, "expense", None, "AMAZON.COM*AB12");
        tx(&conn, "3", "chk", "2026-01-03", 7_000, "expense", None, "Amazonia Cafe");
        let (text, amount, count) = spent(&conn, "how much did i spend at Amazon");
        assert_eq!((amount, count), (4_000, 2));
        assert_eq!(text, "You spent $40.00 at Amazon (Amazon Marketplace, AMAZON.COM*AB12) (2 transactions)");
        assert_eq!(spent(&conn, "how much did i spend on amazon").1, 4_000);
    }

    #[test]
    fn a_payee_name_is_not_read_as_a_category() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 3_000, "expense", Some("Shopping"), "Home Depot");
        tx(&conn, "2", "chk", "2026-01-02", 9_000, "expense", Some("Food"), "Food");
        assert_eq!(spent(&conn, "how much did i spend at home depot").1, 3_000);
        // a payee called like a category needs "at"
        assert_eq!(extract_entities("how much did i spend on food", &conn).merchant, None);
        assert_eq!(extract_entities("how much did i spend at food", &conn).merchant.as_deref(), Some("Food"));
    }

    #[test]
    fn short_payees_match_whole_words_only() {
        let conn = db();
        for (id, payee) in [("1", "BP"), ("2", "H&M"), ("3", "Ace"), ("4", "Lidl"), ("5", "X")] {
            tx(&conn, id, "chk", "2026-01-01", 1_000, "expense", None, payee);
        }
        for q in [
            "how much did i spend",
            "how much space did the subprime loan take",
            "did i spend anything",
            "show my biggest expenses",
        ] {
            assert_eq!(extract_entities(q, &conn).merchant, None, "{q}");
        }
        for (q, payee) in [("spend at bp", "BP"), ("spend at h&m", "H&M"), ("spend at ace", "Ace"), ("spend at x", "X")] {
            assert_eq!(extract_entities(q, &conn).merchant.as_deref(), Some(payee), "{q}");
        }
        assert_eq!(spent(&conn, "how much did i spend at ace").1, 1_000);
    }

    #[test]
    fn transaction_search_matches_whole_words_in_payee_or_description() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 1_000, "expense", None, "BP");
        tx(&conn, "2", "chk", "2026-01-02", 2_000, "expense", None, "Card");
        tx(&conn, "3", "chk", "2026-01-03", 3_000, "expense", None, "Bank");
        conn.execute_batch(
            "UPDATE transactions SET description = 'BP fuel' WHERE id = '2';
             UPDATE transactions SET description = 'subprime' WHERE id = '3';",
        ).unwrap();
        let (rows, sum) = list(ask(&conn, "show transactions at bp").0);
        assert_eq!(rows.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["2", "1"]);
        assert_eq!(sum, 3_000);
    }

    #[test]
    fn a_payee_containing_vs_is_not_a_comparison() {
        let conn = db();
        tx(&conn, "1", "chk", "2026-01-01", 1_200, "expense", None, "CVS");
        assert_eq!(spent(&conn, "how much did i spend at CVS").1, 1_200);
    }

    #[test]
    fn budget_question_about_a_category_answers_only_it() {
        let conn = db();
        let now = Local::now().date_naive();
        conn.execute(
            "INSERT INTO budgets (id, year, month, created_at, updated_at) VALUES ('b', ?1, ?2, '', '')",
            params![now.year(), now.month()],
        ).unwrap();
        for (id, name, budgeted) in [("f", "Food", 10_000), ("s", "Shopping", 1_000)] {
            conn.execute(
                "INSERT INTO budget_items (id, budget_id, category_id, budgeted, rollover_amount, created_at, updated_at)
                 VALUES (?1, 'b', ?2, ?3, 0, '', '')",
                params![id, cat(&conn, name), budgeted],
            ).unwrap();
        }
        tx(&conn, "1", "chk", &today(), 5_000, "expense", Some("Food"), "Food");
        tx(&conn, "2", "chk", &today(), 2_000, "expense", Some("Shopping"), "B");

        let names = |q: &str| {
            let (card, text) = ask(&conn, q);
            let CardData::BudgetStatus { items, .. } = card else { panic!("not budget") };
            (items.into_iter().map(|i| i.category_name).collect::<Vec<_>>(), text)
        };
        assert_eq!(names("Am I over budget on Food?"), (vec!["Food".to_string()], "Food is within budget for this month".to_string()));
        assert_eq!(names("am i over budget on shopping").1, "Over budget on: Shopping (this month)");
        assert_eq!(names("am i over budget on pets").0.len(), 2); // not a category here
        assert_eq!(names("am i over budget on education").1, "No budget set for Education this month");
        assert_eq!(names("am i over budget").0.len(), 2);
    }

    #[test]
    fn transaction_list_totals_cover_every_match() {
        let conn = db();
        for i in 0..25 {
            tx(&conn, &format!("e{i}"), "chk", "2026-02-01", 1_000, "expense", None, "Aldi");
        }
        tx(&conn, "old", "chk", "2025-01-01", 7_000, "income", None, "Aldi");
        let (card, text) = ask(&conn, "show transactions at aldi");
        let CardData::TransactionList { transactions, total, spent, received, count, .. } = card else {
            panic!("not a list")
        };
        assert_eq!((transactions.len(), count, total, spent, received), (20, 26, 25_000, 25_000, 7_000));
        assert_eq!(text, "26 transactions: $250.00 spent, $70.00 received (only the newest 20 are listed)");

        // the amount filter applies to the totals too
        let (card, text) = ask(&conn, "show transactions over $50");
        let CardData::TransactionList { count, .. } = card else { panic!("not a list") };
        assert_eq!((count, text.as_str()), (1, "1 transactions totaling $70.00"));
    }

    #[test]
    fn may_is_a_month_only_when_it_reads_as_one() {
        let conn = db();
        let month = |q: &str| extract_entities(q, &conn).date_period.map(|p| p.label);
        for q in [
            "what may I spend",
            "may I see my transactions",
            "how much may we have spent",
            "what I may spend on food",
            "show spending and may I see it",
        ] {
            assert_eq!(month(q), None, "{q}");
        }
        for q in ["spending in May", "total for May", "how much did i spend in may?", "May spending", "what did i spend may"] {
            assert!(month(q).is_some_and(|l| l.starts_with("May ")), "{q}: {:?}", month(q));
        }
        assert_eq!(month("May 2026").as_deref(), Some("May 2026"));
        assert_eq!(month("spending may 2024").as_deref(), Some("May 2024"));
        let e = extract_entities("compare May 2025 vs May 2026", &conn);
        assert_eq!(
            (e.date_period.unwrap().label, e.comparison_period.unwrap().label),
            ("May 2025".to_string(), "May 2026".to_string())
        );

        tx(&conn, "1", "chk", "2026-05-10", 1_000, "expense", None, "A");
        tx(&conn, "2", "chk", "2026-06-10", 2_000, "expense", None, "A");
        assert_eq!(spent(&conn, "how much did i spend in May 2026").1, 1_000);
        assert_eq!(spent(&conn, "what may i spend").1, 3_000);
    }

    #[test]
    fn compare_this_week_compares_with_last_week() {
        let conn = db();
        let now = Local::now().date_naive();
        let monday = now - Duration::days(now.weekday().num_days_from_monday() as i64);
        let day = |back: i64| (monday - Duration::days(back)).format("%Y-%m-%d").to_string();
        tx(&conn, "1", "chk", &day(0), 1_000, "expense", None, "A");
        tx(&conn, "2", "chk", &day(7), 3_000, "expense", None, "A");
        tx(&conn, "3", "chk", &day(1), 500, "expense", None, "A");
        tx(&conn, "4", "chk", &day(8), 90_000, "expense", None, "A");
        let (_, text) = ask(&conn, "compare this week");
        assert_eq!(text, "This week: $10.00 | Last week: $35.00 | -$25.00 (-71.4%)");
    }
}
