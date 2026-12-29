use rusqlite::Connection;
use crate::error::AppResult;
use crate::models::ai_search::*;
use crate::helpers::ai_sql_builder::{comparison_periods, BuiltQuery};

pub fn execute_and_format(
    queries: &[BuiltQuery],
    intent_match: &IntentMatch,
    conn: &Connection,
) -> AppResult<(CardData, String)> {
    match intent_match.intent {
        SearchIntent::SpendingTotal | SearchIntent::SpendingByCategory => {
            format_total_card(queries, intent_match, conn)
        }
        SearchIntent::CategoryDetail => {
            format_breakdown_card(queries, intent_match, conn)
        }
        SearchIntent::SpendingComparison => {
            format_comparison_card(queries, intent_match, conn)
        }
        SearchIntent::IncomeTotal => {
            format_income_card(queries, intent_match, conn)
        }
        SearchIntent::BalanceCheck | SearchIntent::NetWorth => {
            format_account_summary(queries, intent_match, conn)
        }
        SearchIntent::BudgetStatus => {
            format_budget_card(queries, intent_match, conn)
        }
        SearchIntent::TransactionSearch | SearchIntent::TopExpenses => {
            format_transaction_list(queries, intent_match, conn)
        }
        SearchIntent::TopMerchants => {
            format_breakdown_card(queries, intent_match, conn)
        }
        SearchIntent::RecurringCheck => {
            format_recurring_list(queries, intent_match, conn)
        }
    }
}

fn format_total_card(queries: &[BuiltQuery], im: &IntentMatch, conn: &Connection) -> AppResult<(CardData, String)> {
    let q = &queries[0];
    let (total, count): (i64, i64) = execute_row2(conn, &q.sql, &q.params)?;

    let period_label = im.entities.date_period.as_ref()
        .map(|dp| dp.label.clone())
        .unwrap_or_else(|| "All time".to_string());

    let mut top_items = vec![];
    if queries.len() > 1 {
        let q2 = &queries[1];
        top_items = execute_breakdown(conn, &q2.sql, &q2.params)?;
    }

    // With one matching payee its own name is used; with several, they are all named.
    let merchant = im.entities.merchant.as_ref().map(|m| match top_items.as_slice() {
        [only] => (only.name.clone(), String::new()),
        [] => (m.clone(), String::new()),
        several => {
            let names: Vec<&str> = several.iter().take(3).map(|i| i.name.as_str()).collect();
            let more = if several.len() > 3 { " and others" } else { "" };
            (m.clone(), format!(" ({}{more})", names.join(", ")))
        }
    });

    let category = im.entities.category_name.as_ref();
    let label = match (category, &merchant) {
        (Some(cat), Some((m, _))) => format!("{cat} at {m}"),
        (Some(cat), None) => cat.clone(),
        (None, Some((m, _))) => m.clone(),
        (None, None) => "Total Spending".to_string(),
    };
    let when = if period_label != "All time" {
        format!(" {}", period_phrase(&period_label))
    } else {
        String::new()
    };

    // Check for grand-total query (appended when wants_percentage + category or merchant)
    let narrowed = im.entities.category_id.is_some() || im.entities.merchant.is_some();
    let pct_text = if im.entities.wants_percentage && narrowed {
        let last = &queries[queries.len() - 1];
        let grand_total = execute_single_i64(conn, &last.sql, &last.params)?;
        (grand_total > 0).then(|| ((total as f64 / grand_total as f64) * 100.0, grand_total))
    } else {
        None
    };

    let text = match (&merchant, pct_text) {
        (Some((m, _)), _) if count == 0 => {
            let within = category.map(|c| format!(" in {c}")).unwrap_or_default();
            format!("No spending found for {m}{within}{when}")
        }
        (_, Some((pct, grand_total))) => format!(
            "{} is {:.1}% of your total spending ({}){} ({} transactions)",
            label,
            pct,
            format_dollars(grand_total),
            when,
            count
        ),
        (Some((m, payees)), None) => {
            let on = category.map(|c| format!(" on {}", c.to_lowercase())).unwrap_or_default();
            format!("You spent {}{on} at {m}{payees}{when} ({count} transactions)", format_dollars(total))
        }
        (None, None) => format!(
            "You spent {} on {}{} ({} transactions)",
            format_dollars(total),
            label.to_lowercase(),
            when,
            count
        ),
    };

    Ok((CardData::Total {
        label,
        amount: total,
        count,
        period_label,
        comparison_amount: None,
        comparison_count: None,
        change_pct: None,
        top_items,
    }, text))
}

fn format_income_card(queries: &[BuiltQuery], im: &IntentMatch, conn: &Connection) -> AppResult<(CardData, String)> {
    let q = &queries[0];
    let (total, count): (i64, i64) = execute_row2(conn, &q.sql, &q.params)?;

    let period_label = im.entities.date_period.as_ref()
        .map(|dp| dp.label.clone())
        .unwrap_or_else(|| "All time".to_string());

    let (label, from) = match &im.entities.category_name {
        Some(cat) => (format!("{cat} income"), format!(" from {cat}")),
        None => ("Total Income".to_string(), String::new()),
    };
    let text = format!("You earned {}{} {} ({} transactions)", format_dollars(total), from, period_label.to_lowercase(), count);

    Ok((CardData::Total {
        label,
        amount: total,
        count,
        period_label,
        comparison_amount: None,
        comparison_count: None,
        change_pct: None,
        top_items: vec![],
    }, text))
}

fn format_comparison_card(queries: &[BuiltQuery], im: &IntentMatch, conn: &Connection) -> AppResult<(CardData, String)> {
    let current: i64 = execute_single_i64(conn, &queries[0].sql, &queries[0].params)?;
    let previous: i64 = execute_single_i64(conn, &queries[1].sql, &queries[1].params)?;

    let change = current - previous;
    let change_pct = if previous > 0 { (change as f64 / previous as f64) * 100.0 } else { 0.0 };

    let (current_period, previous_period) =
        comparison_periods(&im.entities, chrono::Local::now().date_naive());
    let (current_label, previous_label) = (current_period.label, previous_period.label);

    let at = merchant_phrase("at", &im.entities);
    let sign = match change.signum() { 1 => "+", -1 => "-", _ => "" };
    let mut text = format!(
        "{}: {} | {}: {} | {}{} ({}{:.1}%)",
        current_label, format_dollars(current),
        previous_label, format_dollars(previous),
        sign, format_dollars(change.abs()),
        sign, change_pct.abs()
    );
    if let Some(m) = &im.entities.merchant {
        if current == 0 && previous == 0 {
            text = format!("No spending found for {m} in {current_label} or {previous_label}");
        }
    }

    let label = match &im.entities.category_name {
        Some(cat) => format!("{cat} Spending Comparison{at}"),
        None => format!("Spending Comparison{at}"),
    };

    Ok((CardData::Comparison {
        label,
        current_label,
        current_amount: current,
        previous_label,
        previous_amount: previous,
        change_amount: change,
        change_pct,
    }, text))
}

fn format_account_summary(queries: &[BuiltQuery], _im: &IntentMatch, conn: &Connection) -> AppResult<(CardData, String)> {
    let q = &queries[0];
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = q.params.iter().map(|p| p as &dyn rusqlite::types::ToSql).collect();
    let mut stmt = conn.prepare(&q.sql)?;
    let accounts: Vec<AccountItem> = stmt.query_map(params_ref.as_slice(), |row| {
        Ok(AccountItem {
            name: row.get(1)?,
            account_type: row.get(2)?,
            balance: row.get(3)?,
        })
    })?.collect::<Result<_, _>>()?;

    let net_worth: i64 = accounts.iter().map(|a| a.balance).sum();
    let text = format!("Total: {} across {} accounts", format_dollars(net_worth), accounts.len());

    Ok((CardData::AccountSummary { accounts, net_worth }, text))
}

fn format_budget_card(queries: &[BuiltQuery], im: &IntentMatch, conn: &Connection) -> AppResult<(CardData, String)> {
    let q = &queries[0];
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = q.params.iter().map(|p| p as &dyn rusqlite::types::ToSql).collect();
    let mut stmt = conn.prepare(&q.sql)?;
    let items: Vec<BudgetStatusItem> = stmt.query_map(params_ref.as_slice(), |row| {
        let budgeted: i64 = row.get(2)?;
        let spent: i64 = row.get(3)?;
        let rollover_amount: i64 = row.get(4)?;
        Ok(BudgetStatusItem {
            category_name: row.get(0)?,
            color: row.get::<_, Option<String>>(1)?.unwrap_or_else(|| "#888".to_string()),
            budgeted,
            spent,
            available: budgeted + rollover_amount - spent,
        })
    })?.collect::<Result<_, _>>()?;

    let period_label = im.entities.date_period.as_ref()
        .map(|dp| dp.label.clone())
        .unwrap_or_else(|| "This month".to_string());

    let over_budget: Vec<&BudgetStatusItem> = items.iter().filter(|i| i.available < 0).collect();
    let category = im.entities.category_name.as_ref();
    let text = if items.is_empty() {
        match category {
            Some(c) => format!("No budget set for {c} {}", period_phrase(&period_label)),
            None => format!("No budget set for {}", period_label.to_lowercase()),
        }
    } else if let (Some(c), true) = (category, over_budget.is_empty()) {
        format!("{c} is within budget for {}", period_phrase(&period_label))
    } else if over_budget.is_empty() {
        format!("All {} categories are within budget for {}", items.len(), period_label.to_lowercase())
    } else {
        let names: Vec<String> = over_budget.iter().map(|i| i.category_name.clone()).collect();
        format!("Over budget on: {} ({})", names.join(", "), period_label.to_lowercase())
    };

    Ok((CardData::BudgetStatus { items, period_label }, text))
}

fn format_transaction_list(queries: &[BuiltQuery], im: &IntentMatch, conn: &Connection) -> AppResult<(CardData, String)> {
    let q = &queries[0];
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = q.params.iter().map(|p| p as &dyn rusqlite::types::ToSql).collect();
    let mut stmt = conn.prepare(&q.sql)?;
    let transactions: Vec<TransactionItem> = stmt.query_map(params_ref.as_slice(), |row| {
        Ok(TransactionItem {
            id: row.get(0)?,
            date: row.get(1)?,
            payee: row.get(2)?,
            amount: row.get(3)?,
            kind: row.get(4)?,
            category_name: row.get(5)?,
        })
    })?.collect::<Result<_, _>>()?;

    // (kind, count, sum) over every match; a query that is the whole list has no second one.
    let by_kind: Vec<(String, i64, i64)> = match queries.get(1) {
        Some(q) => {
            let mut stmt = conn.prepare(&q.sql)?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(&q.params), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<_, _>>()?;
            rows
        }
        None => transactions.iter().map(|t| (t.kind.clone(), 1, t.amount.abs())).collect(),
    };

    // Income and expenses are never added together.
    let sum_of = |kind: &str| -> i64 { by_kind.iter().filter(|k| k.0 == kind).map(|k| k.2).sum() };
    let (spent, received) = (sum_of("expense"), sum_of("income"));
    let total = if spent > 0 { spent } else { received };
    let count: i64 = by_kind.iter().map(|k| k.1).sum();

    let label = if let Some(ref m) = im.entities.merchant {
        format!("Transactions at {}", m)
    } else if let Some(ref cat) = im.entities.category_name {
        format!("{} transactions", cat)
    } else if im.intent == SearchIntent::TopExpenses {
        "Largest transactions".to_string()
    } else {
        "Matching transactions".to_string()
    };

    let mut text = if spent > 0 && received > 0 {
        format!("{} transactions: {} spent, {} received", count, format_dollars(spent), format_dollars(received))
    } else {
        format!("{} transactions totaling {}", count, format_dollars(total))
    };
    if count > transactions.len() as i64 {
        text.push_str(&format!(" (only the newest {} are listed)", transactions.len()));
    }

    Ok((CardData::TransactionList { transactions, total, spent, received, count, label }, text))
}

fn format_recurring_list(queries: &[BuiltQuery], _im: &IntentMatch, conn: &Connection) -> AppResult<(CardData, String)> {
    let q = &queries[0];
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = q.params.iter().map(|p| p as &dyn rusqlite::types::ToSql).collect();
    let mut stmt = conn.prepare(&q.sql)?;
    let transactions: Vec<TransactionItem> = stmt.query_map(params_ref.as_slice(), |row| {
        Ok(TransactionItem {
            id: row.get(0)?,
            date: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            payee: row.get(1)?,
            amount: row.get(2)?,
            kind: "recurring".to_string(),
            category_name: row.get::<_, Option<String>>(3)?,
        })
    })?.collect::<Result<_, _>>()?;

    // `category_name` carries the frequency for recurring rows.
    let monthly_total: i64 = transactions.iter()
        .map(|t| monthly_amount(t.amount.abs(), t.category_name.as_deref().unwrap_or_default()))
        .sum();
    let count = transactions.len() as i64;
    let text = format!("{} active subscriptions totaling {}/month", count, format_dollars(monthly_total));

    Ok((CardData::TransactionList {
        transactions,
        total: monthly_total,
        spent: 0,
        received: 0,
        count,
        label: "Active Subscriptions".to_string(),
    }, text))
}

/// A recurring amount as cents per month.
fn monthly_amount(amount: i64, frequency: &str) -> i64 {
    let per_month = match frequency {
        "daily" => 365.0 / 12.0,
        "weekly" => 52.0 / 12.0,
        "biweekly" => 26.0 / 12.0,
        "quarterly" => 1.0 / 3.0,
        "yearly" => 1.0 / 12.0,
        _ => 1.0, // monthly
    };
    (amount as f64 * per_month).round() as i64
}

fn format_breakdown_card(queries: &[BuiltQuery], im: &IntentMatch, conn: &Connection) -> AppResult<(CardData, String)> {
    // CategoryDetail: payees within the category, or the category breakdown without one.
    let index = match (&im.intent, &im.entities.category_id) {
        (SearchIntent::CategoryDetail, Some(_)) => 1,
        (SearchIntent::CategoryDetail, None) => 2,
        _ => 0,
    };
    let q = &queries[index.min(queries.len() - 1)];
    let items = execute_breakdown(conn, &q.sql, &q.params)?;
    let total: i64 = items.iter().map(|i| i.amount).sum();

    let at = merchant_phrase("at", &im.entities);
    let label = match &im.entities.category_name {
        Some(cat) => format!("{cat} — By merchant{at}"),
        None if im.intent == SearchIntent::TopMerchants => format!("Top merchants{at}"),
        None => format!("Spending by category{at}"),
    };

    let text = if let Some(first) = items.first() {
        format!("Top: {} ({})", first.name, format_dollars(first.amount))
    } else if let Some(m) = &im.entities.merchant {
        format!("No spending found for {m}")
    } else {
        "No spending data found".to_string()
    };

    Ok((CardData::Breakdown { label, items, total }, text))
}

// ── Helpers ───────────────────────────────────────────────────────

fn execute_row2(conn: &Connection, sql: &str, params: &[String]) -> AppResult<(i64, i64)> {
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p as &dyn rusqlite::types::ToSql).collect();
    Ok(conn.query_row(sql, params_ref.as_slice(), |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?)
}

fn execute_single_i64(conn: &Connection, sql: &str, params: &[String]) -> AppResult<i64> {
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p as &dyn rusqlite::types::ToSql).collect();
    Ok(conn.query_row(sql, params_ref.as_slice(), |row| row.get(0))?)
}

fn execute_breakdown(conn: &Connection, sql: &str, params: &[String]) -> AppResult<Vec<BreakdownItem>> {
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p as &dyn rusqlite::types::ToSql).collect();
    let mut stmt = conn.prepare(sql)?;
    let rows: Vec<(String, Option<String>, i64)> = stmt.query_map(params_ref.as_slice(), |row| {
        Ok((
            row.get::<_, Option<String>>(0)?.unwrap_or_else(|| "Uncategorized".to_string()),
            row.get(1)?,
            row.get(2)?,
        ))
    })?.collect::<Result<_, _>>()?;

    let total: i64 = rows.iter().map(|(_, _, a)| *a).sum();
    let items: Vec<BreakdownItem> = rows.into_iter().map(|(name, color, amount)| {
        BreakdownItem {
            name,
            color,
            amount,
            percentage: if total > 0 { (amount as f64 / total as f64) * 100.0 } else { 0.0 },
        }
    }).collect();

    Ok(items)
}

fn format_dollars(cents: i64) -> String {
    let dollars = cents.abs() as f64 / 100.0;
    if cents < 0 {
        format!("-${:.2}", dollars)
    } else {
        format!("${:.2}", dollars)
    }
}

/// Plain-English line saying what the answer's SQL actually computes, built from the
/// `IntentMatch`. Mirrors `ai_sql_builder::build_query`, including which slots it ignores.
pub fn describe_intent(im: &IntentMatch) -> String {
    let e = &im.entities;
    let period = e.date_period.as_ref().map(|dp| period_phrase(&dp.label));
    let account = e.account_name.as_ref().map(|a| format!(" on {a}")).unwrap_or_default();
    let category = e.category_name.as_ref().map(|c| format!(" in {c}")).unwrap_or_default();
    let at = merchant_phrase("at", e);
    // Account first, then the period: "Income on Checking, last month".
    let scoped = |base: String| match &period {
        Some(p) => format!("{base}{account}, {p}"),
        None => format!("{base}{account}"),
    };

    match im.intent {
        SearchIntent::SpendingTotal | SearchIntent::SpendingByCategory | SearchIntent::CategoryDetail => {
            match &e.category_name {
                Some(_) => scoped(format!("Spending{category}{at}")),
                None if im.intent == SearchIntent::CategoryDetail => scoped(format!("Spending by category{at}")),
                None if e.merchant.is_some() => scoped(format!("Spending{at}")),
                None => scoped("Total spending".to_string()),
            }
        }
        SearchIntent::SpendingComparison => {
            let (current, previous) = comparison_periods(e, chrono::Local::now().date_naive());
            format!(
                "Spending{category}{at}{account}, {} vs {}",
                period_phrase(&current.label),
                period_phrase(&previous.label)
            )
        }
        SearchIntent::IncomeTotal => {
            scoped(format!("Income{category}{}", merchant_phrase("from", e)))
        }
        SearchIntent::BalanceCheck => match &e.account_name {
            Some(a) => format!("Current balance of {a}"),
            None => "Current balance of every account".to_string(),
        },
        SearchIntent::NetWorth => match &e.account_name {
            Some(a) => format!("Current balance of {a}"),
            None => "Net worth across all accounts".to_string(),
        },
        SearchIntent::BudgetStatus => {
            let month = e.date_period.as_ref()
                .and_then(|dp| dp.start_date.get(..7))
                .map(|m| m.to_string());
            let of = e.category_name.as_ref().map(|c| format!("{c} b")).unwrap_or_else(|| "B".to_string());
            match month {
                Some(m) => format!("{of}udget status for {m}"),
                None => format!("{of}udget status for this month"),
            }
        }
        SearchIntent::TransactionSearch => {
            let mut s = format!("Transactions{at}");
            s.push_str(&category);
            if let Some(t) = e.amount_threshold {
                let op = if e.amount_operator.as_deref() == Some("under") { "under" } else { "over" };
                s.push_str(&format!(" {op} {}", whole_dollars(t)));
            }
            scoped(s)
        }
        SearchIntent::TopMerchants => scoped(format!("Top payees by spending{category}{at}")),
        SearchIntent::TopExpenses => scoped(format!("Largest expenses{category}{at}")),
        SearchIntent::RecurringCheck => format!("Active recurring expenses{account}"),
    }
}

/// " at Aldi" when the question names a merchant.
fn merchant_phrase(preposition: &str, e: &ExtractedEntities) -> String {
    e.merchant.as_ref().map(|m| format!(" {preposition} {m}")).unwrap_or_default()
}

/// "Last month" reads as "last month" mid-sentence; "Q1 2026" and "March 2026" stay as they are.
fn period_phrase(label: &str) -> String {
    let lower_first = ["This ", "Last ", "Today", "Yesterday"]
        .iter()
        .any(|p| label.starts_with(p));
    if lower_first {
        let mut chars = label.chars();
        match chars.next() {
            Some(c) => c.to_lowercase().collect::<String>() + chars.as_str(),
            None => String::new(),
        }
    } else {
        label.to_string()
    }
}

fn whole_dollars(cents: i64) -> String {
    if cents % 100 == 0 {
        format!("${}", cents / 100)
    } else {
        format!("${:.2}", cents as f64 / 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn im(intent: SearchIntent, f: impl FnOnce(&mut ExtractedEntities)) -> IntentMatch {
        let mut entities = ExtractedEntities::default();
        f(&mut entities);
        IntentMatch { intent, confidence: 0.8, entities }
    }

    fn period(label: &str, start: &str) -> Option<DatePeriod> {
        Some(DatePeriod { start_date: start.to_string(), end_date: start.to_string(), label: label.to_string() })
    }

    #[test]
    fn describe_spending_total() {
        assert_eq!(describe_intent(&im(SearchIntent::SpendingTotal, |_| {})), "Total spending");
        let m = im(SearchIntent::SpendingTotal, |e| e.date_period = period("This year", "2026-01-01"));
        assert_eq!(describe_intent(&m), "Total spending, this year");
        let m = im(SearchIntent::SpendingTotal, |e| e.category_name = Some("Food".into()));
        assert_eq!(describe_intent(&m), "Spending in Food");
    }

    #[test]
    fn describe_spending_by_category() {
        let m = im(SearchIntent::SpendingByCategory, |e| {
            e.category_name = Some("Food".into());
            e.date_period = period("Last month", "2026-02-01");
        });
        assert_eq!(describe_intent(&m), "Spending in Food, last month");
    }

    #[test]
    fn describe_category_detail() {
        let m = im(SearchIntent::CategoryDetail, |e| {
            e.category_name = Some("Dining".into());
            e.date_period = period("Q1 2026", "2026-01-01");
        });
        assert_eq!(describe_intent(&m), "Spending in Dining, Q1 2026");
        assert_eq!(describe_intent(&im(SearchIntent::CategoryDetail, |_| {})), "Spending by category");
    }

    #[test]
    fn describe_spending_comparison() {
        assert_eq!(describe_intent(&im(SearchIntent::SpendingComparison, |_| {})), "Spending, this month vs last month");
        let m = im(SearchIntent::SpendingComparison, |e| {
            e.date_period = period("March 2026", "2026-03-01");
            e.comparison_period = period("February 2026", "2026-02-01");
        });
        assert_eq!(describe_intent(&m), "Spending, March 2026 vs February 2026");
    }

    #[test]
    fn describe_income_total() {
        assert_eq!(describe_intent(&im(SearchIntent::IncomeTotal, |_| {})), "Income");
        let m = im(SearchIntent::IncomeTotal, |e| e.date_period = period("Last 30 days", "2026-03-01"));
        assert_eq!(describe_intent(&m), "Income, last 30 days");
    }

    #[test]
    fn describe_balance_check() {
        assert_eq!(describe_intent(&im(SearchIntent::BalanceCheck, |_| {})), "Current balance of every account");
        let m = im(SearchIntent::BalanceCheck, |e| e.account_name = Some("Checking".into()));
        assert_eq!(describe_intent(&m), "Current balance of Checking");
    }

    #[test]
    fn describe_budget_status() {
        assert_eq!(describe_intent(&im(SearchIntent::BudgetStatus, |_| {})), "Budget status for this month");
        let m = im(SearchIntent::BudgetStatus, |e| e.date_period = period("Last month", "2026-02-01"));
        assert_eq!(describe_intent(&m), "Budget status for 2026-02");
    }

    #[test]
    fn describe_transaction_search() {
        let m = im(SearchIntent::TransactionSearch, |e| {
            e.merchant = Some("Starbucks".into());
            e.amount_threshold = Some(2000);
            e.amount_operator = Some("over".into());
        });
        assert_eq!(describe_intent(&m), "Transactions at Starbucks over $20");

        let m = im(SearchIntent::TransactionSearch, |e| {
            e.category_name = Some("Food".into());
            e.amount_threshold = Some(1550);
            e.amount_operator = Some("under".into());
            e.date_period = period("Yesterday", "2026-03-30");
        });
        assert_eq!(describe_intent(&m), "Transactions in Food under $15.50, yesterday");
        assert_eq!(describe_intent(&im(SearchIntent::TransactionSearch, |_| {})), "Transactions");
    }

    #[test]
    fn describe_top_merchants() {
        let m = im(SearchIntent::TopMerchants, |e| e.date_period = period("This month", "2026-03-01"));
        assert_eq!(describe_intent(&m), "Top payees by spending, this month");
        let m = im(SearchIntent::TopMerchants, |e| e.category_name = Some("Food".into()));
        assert_eq!(describe_intent(&m), "Top payees by spending in Food");
    }

    #[test]
    fn describe_top_expenses() {
        let m = im(SearchIntent::TopExpenses, |e| e.date_period = period("This week", "2026-03-23"));
        assert_eq!(describe_intent(&m), "Largest expenses, this week");
    }

    #[test]
    fn describe_recurring_check() {
        assert_eq!(describe_intent(&im(SearchIntent::RecurringCheck, |_| {})), "Active recurring expenses");
    }

    #[test]
    fn describe_net_worth() {
        assert_eq!(describe_intent(&im(SearchIntent::NetWorth, |_| {})), "Net worth across all accounts");
    }
}
