use chrono::{Datelike, Local, NaiveDate, Duration};
use rusqlite::Connection;
use crate::error::AppResult;
use crate::models::ai_search::{DatePeriod, ExtractedEntities};

// ── Top-level extraction ──────────────────────────────────────────

pub fn extract_entities(query: &str, conn: &Connection) -> ExtractedEntities {
    let q = query.trim().to_lowercase().replace('?', "");
    let typed = query.trim().replace('?', ""); // keeps the casing of a merchant's name

    let (mut account_id, mut account_name) = match_account(&q, conn);
    // Budgets are per category, never per payee.
    let merchant = if q.contains("budget") {
        None
    } else {
        match_merchant(&typed, account_name.as_deref(), conn)
    };

    // The merchant's own words are not a category, account or month: "Home Depot" is not Housing.
    let rest = match &merchant {
        Some(m) => format!("{} {}", &typed[..m.span.0], &typed[m.span.1..]).to_lowercase(),
        None => q.clone(),
    };
    if merchant.is_some() {
        (account_id, account_name) = match_account(&rest, conn);
    }

    let (category_id, category_name) = match_category(&rest, conn);
    let (date_period, comparison_period) = parse_periods(&drop_verb_may(&rest));
    let (amount_threshold, amount_operator) = parse_amount(&q);
    let wants_percentage = q.contains("percent") || q.contains('%');

    ExtractedEntities {
        category_id,
        category_name,
        account_id,
        account_name,
        date_period,
        comparison_period,
        amount_threshold,
        amount_operator,
        merchant: merchant.map(|m| m.name),
        wants_percentage,
    }
}

// ── Category fuzzy matcher ────────────────────────────────────────

/// Common words that users say → category names they likely mean.
/// This bridges the gap between natural language and category names.
const CATEGORY_ALIASES: &[(&str, &[&str])] = &[
    ("utilities", &["electricity", "electric", "power", "water", "gas", "utility", "internet", "wifi", "cable", "phone", "cell"]),
    ("food", &["groceries", "grocery", "eating", "meals", "supermarket", "food"]),
    ("dining", &["restaurants", "restaurant", "eating out", "takeout", "delivery", "dining", "lunch", "dinner", "brunch"]),
    ("housing", &["rent", "mortgage", "housing", "apartment", "home"]),
    ("transportation", &["gas", "fuel", "uber", "lyft", "transit", "bus", "subway", "transport", "car", "auto", "parking"]),
    ("entertainment", &["movies", "games", "gaming", "netflix", "spotify", "streaming", "fun", "entertainment", "music"]),
    ("shopping", &["amazon", "clothes", "clothing", "retail", "shopping", "online"]),
    ("health", &["medical", "doctor", "pharmacy", "health", "healthcare", "dental", "vision", "hospital", "prescription", "gym", "fitness", "copay", "deductible"]),
    ("insurance", &["insurance", "premium", "coverage"]),
    ("education", &["tuition", "school", "books", "courses", "education", "learning"]),
    ("subscriptions", &["subscription", "subscriptions", "recurring"]),
    ("travel", &["hotel", "flight", "airfare", "vacation", "travel", "trip"]),
    ("personal", &["haircut", "personal", "beauty", "spa", "salon"]),
    ("pets", &["pet", "pets", "vet", "veterinary", "dog", "cat"]),
    ("gifts", &["gift", "gifts", "donation", "charity", "giving"]),
    ("salary", &["salary", "paycheck", "wages"]), // not "pay": "who do i pay" is about spending
    ("freelance", &["freelance", "contract", "consulting", "gig", "side hustle"]),
    ("investments", &["investment", "investments", "stocks", "dividend", "interest", "returns"]),
];

fn match_category(query: &str, conn: &Connection) -> (Option<String>, Option<String>) {
    let mut stmt = match conn.prepare("SELECT id, name FROM categories") {
        Ok(s) => s,
        Err(_) => return (None, None),
    };
    let cats: Vec<(String, String)> = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .ok()
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default();

    // 1. Exact name on whole words (case-insensitive)
    for (id, name) in &cats {
        if contains_word_or_plural(query, &name.to_lowercase()) {
            return (Some(id.clone()), Some(name.clone()));
        }
    }

    // 2. Alias matching — user said "electricity", we find "Utilities"
    let query_words: Vec<&str> = query.split_whitespace().collect();
    for (cat_name, aliases) in CATEGORY_ALIASES {
        for alias in *aliases {
            // Check if any alias appears in the query
            if contains_word_or_plural(query, alias) {
                // Find this category in the user's actual categories
                for (id, name) in &cats {
                    if name.to_lowercase() == *cat_name
                        || name.to_lowercase().contains(cat_name)
                        || cat_name.contains(&name.to_lowercase())
                    {
                        return (Some(id.clone()), Some(name.clone()));
                    }
                }
            }
        }
    }

    // 3. Fuzzy match (Levenshtein distance) — catches typos
    let mut best_match: Option<(String, String, usize)> = None;
    for (id, name) in &cats {
        let lower = name.to_lowercase();
        for word in &query_words {
            // skip short words; a typo keeps the first letter ("the" is not "Other"),
            // and the "over" of an amount filter is not a typo of it either
            if word.len() < 3 || *word == "over" || word.chars().next() != lower.chars().next() { continue; }
            let dist = levenshtein(word, &lower);
            let threshold = if lower.len() <= 4 { 1 } else if lower.len() <= 6 { 2 } else { 3 };
            if dist <= threshold {
                if best_match.is_none() || dist < best_match.as_ref().unwrap().2 {
                    best_match = Some((id.clone(), name.clone(), dist));
                }
            }
        }
        // Also try matching each word against multi-word category names
        let cat_words: Vec<&str> = lower.split_whitespace().collect();
        for cat_word in &cat_words {
            for word in &query_words {
                if word.len() < 3 || *word == "over" || word.chars().next() != cat_word.chars().next() { continue; }
                let dist = levenshtein(word, cat_word);
                if dist <= 1 {
                    if best_match.is_none() || dist < best_match.as_ref().unwrap().2 {
                        best_match = Some((id.clone(), name.clone(), dist));
                    }
                }
            }
        }
    }

    match best_match {
        Some((id, name, _)) => (Some(id), Some(name)),
        None => (None, None),
    }
}

// ── Account matcher ───────────────────────────────────────────────

fn match_account(query: &str, conn: &Connection) -> (Option<String>, Option<String>) {
    let mut stmt = match conn.prepare("SELECT id, name FROM accounts WHERE is_archived = 0") {
        Ok(s) => s,
        Err(_) => return (None, None),
    };
    let accounts: Vec<(String, String)> = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .ok()
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default();

    // Longest first, so "High-Yield Savings" wins over an account called "Savings".
    accounts
        .iter()
        .filter(|(_, name)| contains_word(query, &name.to_lowercase()))
        .max_by_key(|(_, name)| name.len())
        .map(|(id, name)| (Some(id.clone()), Some(name.clone())))
        .unwrap_or((None, None))
}

/// `word` appears in `text` with no letter or digit on either side.
/// Not a regex: this runs for every alias on every question.
pub(crate) fn contains_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(i, _)| {
        !text[..i].chars().next_back().is_some_and(char::is_alphanumeric)
            && !text[i + word.len()..].chars().next().is_some_and(char::is_alphanumeric)
    })
}

fn contains_word_or_plural(text: &str, word: &str) -> bool {
    contains_word(text, word) || contains_word(text, &format!("{word}s"))
}

// ── Date period parser ────────────────────────────────────────────

fn parse_date_period(query: &str) -> Option<DatePeriod> {
    let today = Local::now().date_naive();

    // Rolling windows
    if let Some(days) = extract_rolling_days(query) {
        let start = today - Duration::days(days);
        return Some(DatePeriod {
            start_date: start.format("%Y-%m-%d").to_string(),
            end_date: today.format("%Y-%m-%d").to_string(),
            label: format!("Last {} days", days),
        });
    }

    // Relative periods
    if query.contains("today") {
        return Some(date_period_single_day(today, "Today"));
    }
    if query.contains("yesterday") {
        let d = today - Duration::days(1);
        return Some(date_period_single_day(d, "Yesterday"));
    }
    if query.contains("this week") {
        let start = today - Duration::days(today.weekday().num_days_from_monday() as i64);
        return Some(DatePeriod {
            start_date: start.format("%Y-%m-%d").to_string(),
            end_date: today.format("%Y-%m-%d").to_string(),
            label: "This week".to_string(),
        });
    }
    if query.contains("last week") {
        let this_monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
        let start = this_monday - Duration::days(7);
        let end = this_monday - Duration::days(1);
        return Some(DatePeriod {
            start_date: start.format("%Y-%m-%d").to_string(),
            end_date: end.format("%Y-%m-%d").to_string(),
            label: "Last week".to_string(),
        });
    }
    if query.contains("this month") {
        let start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1)?;
        return Some(DatePeriod {
            start_date: start.format("%Y-%m-%d").to_string(),
            end_date: today.format("%Y-%m-%d").to_string(),
            label: "This month".to_string(),
        });
    }
    if query.contains("last month") {
        let (y, m) = prev_month(today.year(), today.month());
        let start = NaiveDate::from_ymd_opt(y, m, 1)?;
        let end = NaiveDate::from_ymd_opt(today.year(), today.month(), 1)? - Duration::days(1);
        return Some(DatePeriod {
            start_date: start.format("%Y-%m-%d").to_string(),
            end_date: end.format("%Y-%m-%d").to_string(),
            label: "Last month".to_string(),
        });
    }
    if query.contains("this quarter") {
        let q = (today.month() - 1) / 3;
        let start_month = q * 3 + 1;
        let start = NaiveDate::from_ymd_opt(today.year(), start_month, 1)?;
        return Some(DatePeriod {
            start_date: start.format("%Y-%m-%d").to_string(),
            end_date: today.format("%Y-%m-%d").to_string(),
            label: format!("Q{} {}", q + 1, today.year()),
        });
    }
    if query.contains("this year") {
        let start = NaiveDate::from_ymd_opt(today.year(), 1, 1)?;
        return Some(DatePeriod {
            start_date: start.format("%Y-%m-%d").to_string(),
            end_date: today.format("%Y-%m-%d").to_string(),
            label: format!("{}", today.year()),
        });
    }
    if query.contains("last year") {
        let y = today.year() - 1;
        let start = NaiveDate::from_ymd_opt(y, 1, 1)?;
        let end = NaiveDate::from_ymd_opt(y, 12, 31)?;
        return Some(DatePeriod {
            start_date: start.format("%Y-%m-%d").to_string(),
            end_date: end.format("%Y-%m-%d").to_string(),
            label: format!("{}", y),
        });
    }

    // Quarter references: Q1, Q2, Q3, Q4
    for qn in 1..=4 {
        if contains_word(query, &format!("q{}", qn)) {
            let start_month = (qn - 1) * 3 + 1;
            let end_month = qn * 3;
            let year = today.year();
            let start = NaiveDate::from_ymd_opt(year, start_month, 1)?;
            let end = end_of_month(year, end_month)?;
            return Some(DatePeriod {
                start_date: start.format("%Y-%m-%d").to_string(),
                end_date: end.format("%Y-%m-%d").to_string(),
                label: format!("Q{} {}", qn, year),
            });
        }
    }

    // Named months
    let months = [
        ("january", 1), ("february", 2), ("march", 3), ("april", 4),
        ("may", 5), ("june", 6), ("july", 7), ("august", 8),
        ("september", 9), ("october", 10), ("november", 11), ("december", 12),
        ("jan", 1), ("feb", 2), ("mar", 3), ("apr", 4),
        ("jun", 6), ("jul", 7), ("aug", 8), ("sept", 9), ("sep", 9),
        ("oct", 10), ("nov", 11), ("dec", 12),
    ];
    for (name, m) in months {
        if contains_word(query, name) {
            let year = regex::Regex::new(&format!(r"\b{name}(?:'s)?,?\s+(20\d\d)\b"))
                .ok()
                .and_then(|re| re.captures(query)?[1].parse().ok())
                .unwrap_or(if m > today.month() { today.year() - 1 } else { today.year() });
            let start = NaiveDate::from_ymd_opt(year, m, 1)?;
            let end = end_of_month(year, m)?;
            return Some(DatePeriod {
                start_date: start.format("%Y-%m-%d").to_string(),
                end_date: end.format("%Y-%m-%d").to_string(),
                label: format!("{} {}", start.format("%B"), year),
            });
        }
    }

    None
}

/// Blanks each "may" that is a verb ("what may I spend"), leaving only the month.
fn drop_verb_may(query: &str) -> String {
    let patterns = [
        r"\bmay\b",
        // Before: a word that is only followed by the month.
        r"\b(?:in|for|of|during|since|from|until|till|through|last|this|next|early|late|mid)[\s-]+$",
        // After: a year, a day, or the thing that May's total is of.
        r"^(?:'s|,?\s+(?:20\d\d|\d{1,2}(?:st|nd|rd|th)?\b|spending|expenses|income|budget|transactions|purchases|charges|payments|bills|total))",
        // Weaker hints, which "may I" / "may we" overrule.
        r"\b(?:and|or|to|vs|versus|than|compare|with|between|by|on)\s+$",
        r"^\s*(?:$|(?:vs|versus|and|or|to|compared)\b)",
        r"^\s+(?:i|we|you)\b",
    ];
    let Ok(regexes) = patterns.iter().map(|p| regex::Regex::new(p)).collect::<Result<Vec<_>, _>>() else {
        return query.to_string();
    };
    let [may, before, after, weak_before, weak_after, pronoun] = &regexes[..] else {
        return query.to_string();
    };

    let mut out = query.to_string();
    for m in may.find_iter(query) {
        let (head, tail) = (&query[..m.start()], &query[m.end()..]);
        let is_month = before.is_match(head)
            || after.is_match(tail)
            || (!pronoun.is_match(tail) && (weak_before.is_match(head) || weak_after.is_match(tail)));
        if !is_month {
            out.replace_range(m.range(), "   ");
        }
    }
    out
}

/// The period asked about and, for a comparison, the one it is compared with,
/// in the order the user typed them.
fn parse_periods(query: &str) -> (Option<DatePeriod>, Option<DatePeriod>) {
    let is_comparison = regex::Regex::new(r"\bvs\b|\bversus\b|\bcompar|\b(?:more|less) than last\b")
        .is_ok_and(|re| re.is_match(query));
    if !is_comparison {
        return (parse_date_period(query), None);
    }

    let mentions = regex::Regex::new(
        r"\b(?:today|yesterday|(?:this|last) (?:week|month|year)|this quarter|(?:last|past) \d+ days?|q[1-4]|(?:january|february|march|april|may|june|july|august|september|october|november|december|jan|feb|mar|apr|jun|jul|aug|sept|sep|oct|nov|dec)(?:,?\s+20\d\d)?)\b",
    );
    let mut found = mentions
        .iter()
        .flat_map(|re| re.find_iter(query))
        .filter_map(|m| parse_date_period(m.as_str()).map(|period| (m.as_str(), period)));

    match (found.next(), found.next()) {
        // "compare to last month": the other side is this month (likewise week and year).
        (Some((text, only)), None) => match text.strip_prefix("last ") {
            Some(unit @ ("week" | "month" | "year")) => {
                (parse_date_period(&format!("this {unit}")), Some(only))
            }
            _ => (Some(only), None),
        },
        (first, second) => (first.map(|f| f.1), second.map(|s| s.1)),
    }
}

// ── Amount parser ─────────────────────────────────────────────────

fn parse_amount(query: &str) -> (Option<i64>, Option<String>) {
    if let Ok(re_over) = regex::Regex::new(r"(?:over|above|more than|greater than|exceeding)\s*\$?([\d,]+(?:\.\d{1,2})?)") {
        if let Some(caps) = re_over.captures(query) {
            if let Some(val) = parse_dollar_amount(&caps[1]) {
                return (Some(val), Some("over".to_string()));
            }
        }
    }

    if let Ok(re_under) = regex::Regex::new(r"(?:under|below|less than|cheaper than)\s*\$?([\d,]+(?:\.\d{1,2})?)") {
        if let Some(caps) = re_under.captures(query) {
            if let Some(val) = parse_dollar_amount(&caps[1]) {
                return (Some(val), Some("under".to_string()));
            }
        }
    }

    // Standalone dollar amount (e.g., "transactions $200")
    if let Ok(re_amount) = regex::Regex::new(r"\$\s*([\d,]+(?:\.\d{1,2})?)") {
        if let Some(caps) = re_amount.captures(query) {
            if let Some(val) = parse_dollar_amount(&caps[1]) {
                return (Some(val), Some("over".to_string()));
            }
        }
    }

    (None, None)
}

fn parse_dollar_amount(s: &str) -> Option<i64> {
    let cleaned = s.replace(',', "");
    let f: f64 = cleaned.parse().ok()?;
    Some((f * 100.0).round() as i64) // convert to cents
}

// ── Merchant matcher ──────────────────────────────────────────────

struct Merchant {
    name: String,
    /// Where the question says it, in bytes.
    span: (usize, usize),
}

/// Aliases that are businesses, so they can name a payee and not only a category.
const BRANDS: &[&str] = &["amazon", "uber", "lyft", "netflix", "spotify"];

/// Words that describe a kind of place, time or money, and so name no merchant by themselves.
const GENERIC_WORDS: &[&str] = &[
    "store", "shop", "restaurant", "cafe", "coffee", "bar", "market", "place", "station", "online",
    "bank", "card", "account", "credit", "debit", "mall", "out", "weekend", "christmas", "total",
    "spend", "spent", "money", "budget", "bill", "month", "week", "year", "monday", "tuesday",
    "wednesday", "thursday", "friday", "saturday", "sunday",
];

const MONTHS: &[&str] = &[
    "january", "february", "march", "april", "may", "june", "july", "august", "september",
    "october", "november", "december", "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep",
    "sept", "oct", "nov", "dec",
];

/// A merchant's name in a question ends before any of these.
const NAME_ENDS: &[&str] = &[
    "in", "on", "at", "for", "from", "to", "by", "with", "using", "this", "last", "past", "next",
    "since", "during", "so", "today", "yesterday", "tonight", "vs", "versus", "compared",
    "between", "over", "under", "above", "below", "than", "per", "each", "every", "and", "or",
    "lately", "recently", "altogether", "overall", "total", "combined", "yet", "ever", "did", "do",
    "does", "have", "has", "am", "is", "was", "were", "q1", "q2", "q3", "q4",
];

/// "at all", "at the moment", "at my bank": not the start of a name.
const NOT_NAMES: &[&str] = &[
    "all", "least", "most", "once", "any", "my", "our", "your", "his", "her", "their", "this",
    "that", "these", "those", "present", "night", "home", "work", "some", "every", "each", "what",
    "which", "moment", "point", "end", "start", "beginning", "average", "it", "them", "one",
    "same", "other", "first", "time", "times",
];

struct Word {
    start: usize,
    end: usize,
    /// Lowercase, without apostrophes.
    text: String,
    possessive: bool,
}

fn words(s: &str) -> Vec<Word> {
    let apostrophe = |c: char| matches!(c, '\'' | '\u{2018}' | '\u{2019}');
    s.split(|c: char| !c.is_alphanumeric() && !apostrophe(c))
        .filter_map(|raw| {
            let text: String = raw.chars().filter(|c| !apostrophe(*c)).collect::<String>().to_lowercase();
            let start = raw.as_ptr() as usize - s.as_ptr() as usize;
            let possessive = raw.strip_suffix(['s', 'S']).is_some_and(|r| r.ends_with(apostrophe));
            (!text.is_empty()).then_some(Word { start, end: start + raw.len(), text, possessive })
        })
        .collect()
}

fn joined(s: &str) -> String {
    words(s).into_iter().map(|w| w.text).collect()
}

/// Where `name` stands in `text` as whole words. Punctuation and spacing inside the name
/// are ignored ("7-Eleven" is "7eleven"), but it never starts or ends inside a word.
fn find_name(text: &str, name: &str) -> Option<(usize, usize)> {
    let needle = joined(name);
    let hay = words(text);
    for (i, first) in hay.iter().enumerate() {
        let mut run = String::new();
        for word in &hay[i..] {
            run.push_str(&word.text);
            if run == needle || (word.possessive && run.strip_suffix('s') == Some(needle.as_str())) {
                return Some((first.start, word.end));
            }
            if run.len() > needle.len() + 1 {
                break;
            }
        }
    }
    None
}

/// The distinct values of a `transactions` text column (a fixed literal) that contain
/// `name` as whole words.
pub(crate) fn matching_values(conn: &Connection, column: &str, name: &str) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT DISTINCT {column} FROM transactions WHERE {column} != '' AND kind != 'transfer'"
    ))?;
    let values = stmt.query_map([], |row| row.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    Ok(values.into_iter().filter(|v| find_name(v, name).is_some()).collect())
}

/// Every word is a category, an alias of one, a month or another generic word.
fn is_generic(phrase: &str, categories: &[String]) -> bool {
    let generic = |w: &str| {
        GENERIC_WORDS.contains(&w)
            || MONTHS.contains(&w)
            || categories.iter().any(|c| c == w)
            || CATEGORY_ALIASES
                .iter()
                .any(|(cat, aliases)| *cat == w || (!BRANDS.contains(&w) && aliases.contains(&w)))
    };
    words(phrase)
        .iter()
        .all(|w| generic(&w.text) || w.text.strip_suffix('s').is_some_and(generic))
}

/// The span of the name that follows a preposition, if the words there look like one.
fn named_phrase(text: &str, from: usize, categories: &[String]) -> Option<(usize, usize)> {
    let mut span: Option<(usize, usize)> = None;
    for raw in text[from..].split_whitespace() {
        let word = raw.trim_end_matches([',', ';', ':', '.', '!']);
        let lower = word.to_lowercase();
        if span.is_none() && matches!(lower.as_str(), "the" | "a" | "an") {
            continue;
        }
        let is_year = lower.len() == 4 && lower.starts_with("20") && lower.parse::<u32>().is_ok();
        if NAME_ENDS.contains(&lower.as_str())
            || MONTHS.contains(&lower.as_str())
            || is_year
            || (span.is_none() && (NOT_NAMES.contains(&lower.as_str()) || lower.starts_with('$')))
        {
            break;
        }
        let start = raw.as_ptr() as usize - text.as_ptr() as usize;
        span = Some((span.map_or(start, |s| s.0), start + word.len()));
        if word.len() != raw.len() {
            break;
        }
    }
    span.filter(|&(s, e)| !is_generic(&text[s..e], categories))
}

fn strings(conn: &Connection, sql: &str) -> Vec<String> {
    let Ok(mut stmt) = conn.prepare(sql) else { return Vec::new() };
    stmt.query_map([], |row| row.get(0))
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

/// The merchant a question names: a known payee, part of one ("at Amazon" for
/// "Amazon Marketplace"), or a name after "at" that no payee has.
fn match_merchant(question: &str, account: Option<&str>, conn: &Connection) -> Option<Merchant> {
    let payees = strings(
        conn,
        "SELECT DISTINCT payee FROM transactions WHERE payee != '' AND kind != 'transfer'",
    );
    let categories: Vec<String> = strings(conn, "SELECT name FROM categories")
        .iter()
        .map(|c| c.to_lowercase())
        .collect();
    let asked = words(question);
    // "at X" or "at the X"
    let follows_at = |start: usize| {
        let mut before = asked.iter().rev().filter(|w| w.start < start).map(|w| w.text.as_str());
        match before.next() {
            Some("the") => before.next() == Some("at"),
            word => word == Some("at"),
        }
    };

    // 1. A payee's whole name; the longest wins.
    let exact = payees
        .iter()
        .filter_map(|p| find_name(question, p).map(|span| (p, span)))
        .filter(|(p, span)| {
            // the account name hides a payee inside it: "Visa Card" over "Visa"
            !account.is_some_and(|a| find_name(a, p).is_some())
                && (follows_at(span.0) || (joined(p).chars().count() > 1 && !is_generic(p, &categories)))
        })
        .max_by_key(|(p, _)| joined(p).len());
    if let Some((payee, span)) = exact {
        return Some(Merchant { name: payee.clone(), span });
    }

    // 2. Part of a payee's name, after "at" first, then "on" or "from".
    let mut unknown: Option<(usize, usize)> = None;
    for preposition in ["at", "on", "from"] {
        for word in asked.iter().filter(|w| w.text == preposition) {
            let Some(span) = named_phrase(question, word.end, &categories) else { continue };
            let phrase = &question[span.0..span.1];
            if account.is_some_and(|a| find_name(a, phrase).is_some()) {
                continue;
            }
            let found: Vec<&String> = payees.iter().filter(|p| find_name(p, phrase).is_some()).collect();
            match found.as_slice() {
                [] if preposition == "at" => unknown = unknown.or(Some(span)),
                [] => {}
                [only] => return Some(Merchant { name: (*only).clone(), span }),
                _ => return Some(Merchant { name: phrase.to_string(), span }),
            }
        }
    }

    // 3. A one-letter typo of a one-word payee, only where an unknown name allows it.
    let typo = asked
        .iter()
        .filter(|w| unknown.map_or(true, |span| (w.start, w.end) == span))
        .filter(|w| w.text.chars().count() >= 5 && !is_generic(&w.text, &categories))
        .find_map(|w| {
            payees
                .iter()
                .find(|p| {
                    let name = joined(p);
                    words(p).len() == 1
                        && name.chars().next() == w.text.chars().next()
                        && levenshtein(&w.text, &name) == 1
                })
                .map(|p| Merchant { name: p.clone(), span: (w.start, w.end) })
        });

    // 4. A name no payee has.
    typo.or_else(|| unknown.map(|span| Merchant { name: question[span.0..span.1].to_string(), span }))
}

// ── Helpers ───────────────────────────────────────────────────────

fn extract_rolling_days(query: &str) -> Option<i64> {
    let re = regex::Regex::new(r"(?:last|past)\s+(\d+)\s+days?").ok()?;
    let caps = re.captures(query)?;
    caps[1].parse().ok()
}

pub(crate) fn prev_month(year: i32, month: u32) -> (i32, u32) {
    if month == 1 { (year - 1, 12) } else { (year, month - 1) }
}

pub(crate) fn end_of_month(year: i32, month: u32) -> Option<NaiveDate> {
    if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1).map(|d| d - Duration::days(1))
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1).map(|d| d - Duration::days(1))
    }
}

pub(crate) fn date_period_single_day(date: NaiveDate, label: &str) -> DatePeriod {
    DatePeriod {
        start_date: date.format("%Y-%m-%d").to_string(),
        end_date: date.format("%Y-%m-%d").to_string(),
        label: label.to_string(),
    }
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (m, n) = (a.len(), b.len());
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for i in 0..=m { dp[i][0] = i; }
    for j in 0..=n { dp[0][j] = j; }
    for i in 1..=m {
        for j in 1..=n {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
        }
    }
    dp[m][n]
}

// ── Tests ─────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_levenshtein() {
        assert_eq!(levenshtein("dining", "dining"), 0);
        assert_eq!(levenshtein("dinning", "dining"), 1);
        assert_eq!(levenshtein("food", "good"), 1);
        assert_eq!(levenshtein("cat", "car"), 1);
    }

    #[test]
    fn test_parse_date_last_month() {
        let result = parse_date_period("how much did i spend last month");
        assert!(result.is_some());
        assert_eq!(result.as_ref().unwrap().label, "Last month");
    }

    #[test]
    fn test_parse_date_this_year() {
        let result = parse_date_period("total spending this year");
        assert!(result.is_some());
        let today = Local::now().date_naive();
        assert!(result.as_ref().unwrap().label.contains(&today.year().to_string()));
    }

    #[test]
    fn test_parse_date_rolling() {
        let result = parse_date_period("spending in the last 30 days");
        assert!(result.is_some());
        assert_eq!(result.as_ref().unwrap().label, "Last 30 days");
    }

    #[test]
    fn test_parse_amount_over() {
        let (amt, op) = parse_amount("transactions over $200");
        assert_eq!(amt, Some(20000)); // cents
        assert_eq!(op.as_deref(), Some("over"));
    }

    #[test]
    fn test_parse_amount_under() {
        let (amt, op) = parse_amount("purchases under $50");
        assert_eq!(amt, Some(5000));
        assert_eq!(op.as_deref(), Some("under"));
    }

    #[test]
    fn test_parse_amount_dollar_sign() {
        let (amt, op) = parse_amount("show me transactions $100");
        assert_eq!(amt, Some(10000));
        assert!(op.is_some());
    }

    #[test]
    fn test_category_match_exact() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE categories (id TEXT, name TEXT);
            INSERT INTO categories VALUES ('c1', 'Dining');
            INSERT INTO categories VALUES ('c2', 'Groceries');").unwrap();
        let (id, name) = match_category("spending on dining", &conn);
        assert_eq!(id.as_deref(), Some("c1"));
        assert_eq!(name.as_deref(), Some("Dining"));
    }

    #[test]
    fn test_category_fuzzy_match() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE categories (id TEXT, name TEXT);
            INSERT INTO categories VALUES ('c1', 'Dining');").unwrap();
        let (id, _) = match_category("how much on dinning", &conn);
        assert_eq!(id.as_deref(), Some("c1")); // Levenshtein 1
    }

    #[test]
    fn test_merchant_match() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE transactions (id TEXT, payee TEXT, amount INTEGER, kind TEXT, date TEXT, category_id TEXT, account_id TEXT, description TEXT);
            INSERT INTO transactions VALUES ('t1', 'Netflix', -1599, 'expense', '2026-01-01', NULL, 'a1', '');").unwrap();
        let result = match_merchant("how much at netflix", None, &conn);
        assert_eq!(result.map(|m| m.name).as_deref(), Some("Netflix"));
    }

    fn defaults() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::migrations::run_migrations(&conn).unwrap();
        conn
    }

    #[test]
    fn month_names_match_whole_words_only() {
        for q in ["spending at walmart", "my junior account", "decor shop", "markets", "aprons"] {
            assert!(parse_date_period(q).is_none(), "{q}");
        }
        assert!(parse_date_period("spending in mar").unwrap().label.starts_with("March "));
        assert!(parse_date_period("march's total").unwrap().label.starts_with("March "));
    }

    #[test]
    fn category_aliases_match_whole_words_only() {
        let conn = defaults();
        for q in [
            "how much on my credit card",
            "business total",
            "space heater",
            "monthly total",
            "who do i pay the most",
            "where does my money go",
            "show me transactions over $200",
        ] {
            assert_eq!(match_category(q, &conn).1, None, "{q}");
        }
        assert_eq!(match_category("spending on my car", &conn).1.as_deref(), Some("Transportation"));
        assert_eq!(match_category("our cars", &conn).1.as_deref(), Some("Transportation"));
    }

    #[test]
    fn dollar_amounts_are_rounded_to_cents() {
        assert_eq!(parse_amount("over $19.99").0, Some(1999));
        assert_eq!(parse_amount("over $0.29").0, Some(29));
        assert_eq!(parse_amount("over $1,234.57").0, Some(123457));
    }
}
