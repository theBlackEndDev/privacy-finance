use serde::{Deserialize, Serialize};

/// A debt in the payoff plan. Rates are thousandths of a percent (22.99% = 22990).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Debt {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub account_id: Option<String>,
    pub payee: Option<String>,
    /// Amount owed now. Negative means the linked account is in credit.
    pub balance: i64,
    pub balance_date: String,
    pub apr_milli: i64,
    pub min_payment: i64,
    /// What this debt adds to the fixed monthly total, kept after it is paid off.
    pub base_payment: i64,
    pub monthly_charges: i64,
    pub promo_apr_milli: Option<i64>,
    pub promo_end_date: Option<String>,
    pub paid_this_month: i64,
    /// The part of `paid_this_month` that `balance` already includes.
    pub paid_in_balance: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebtInput {
    pub name: String,
    pub kind: String,
    pub account_id: Option<String>,
    pub payee: Option<String>,
    pub balance: i64,
    pub balance_date: String,
    pub apr_milli: i64,
    pub min_payment: i64,
    pub base_payment: i64,
    pub monthly_charges: i64,
    pub promo_apr_milli: Option<i64>,
    pub promo_end_date: Option<String>,
}

/// Something already in the app that looks like a debt but is not in the plan.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebtSuggestion {
    pub name: String,
    pub kind: String,
    pub account_id: Option<String>,
    pub payee: Option<String>,
    pub balance: i64,
    pub payment: i64,
    pub monthly_charges: i64,
}
