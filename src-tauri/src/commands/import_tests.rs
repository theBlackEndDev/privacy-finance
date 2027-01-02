#[cfg(test)]
mod tests {
    use crate::commands::import::{parse_amount, preview_csv, row_hash_pub};
    use crate::models::import::ColumnMapping;
    use std::io::Write;
    use tempfile::NamedTempFile;

    // ── parse_amount unit tests ──────────────────────────────────────────────

    #[test]
    fn amount_plain() {
        assert_eq!(parse_amount("42.99").unwrap(), 4299);
    }

    #[test]
    fn amount_negative() {
        assert_eq!(parse_amount("-42.99").unwrap(), -4299);
    }

    #[test]
    fn amount_parentheses_negative() {
        assert_eq!(parse_amount("(42.99)").unwrap(), -4299);
    }

    #[test]
    fn amount_us_thousands_separator() {
        assert_eq!(parse_amount("$1,234.56").unwrap(), 123456);
    }

    #[test]
    fn amount_european_format() {
        assert_eq!(parse_amount("1.234,56").unwrap(), 123456);
    }

    #[test]
    fn amount_integer_no_decimals() {
        assert_eq!(parse_amount("100").unwrap(), 10000);
    }

    #[test]
    fn amount_parentheses_with_thousands() {
        assert_eq!(parse_amount("(1,234.56)").unwrap(), -123456);
    }

    #[test]
    fn parse_amount_review_cases() {
        assert_eq!(parse_amount("$-42.99").unwrap(), -4299);
        assert_eq!(parse_amount("$(42.99)").unwrap(), -4299);
        assert_eq!(parse_amount("42.99-").unwrap(), -4299);
        assert_eq!(parse_amount("−42.99").unwrap(), -4299);
        assert!(parse_amount("2024-01-15").is_err());
        assert!(parse_amount("Check #105").is_err());
        assert_eq!(parse_amount("1.234").unwrap(), 123400);
        assert_eq!(parse_amount("1.234.567").unwrap(), 123456700);
        assert!(parse_amount("1,2,3").is_err());
        assert_eq!(parse_amount("1.234,56").unwrap(), 123456);
        // Leading zero or empty integer part is always a decimal
        assert_eq!(parse_amount("0.125").unwrap(), 13);
        assert_eq!(parse_amount("0.500").unwrap(), 50);
        assert_eq!(parse_amount(".50").unwrap(), 50);
        assert_eq!(parse_amount("$.50").unwrap(), 50);
        assert_eq!(parse_amount("0,125").unwrap(), 13);
        assert_eq!(parse_amount(",50").unwrap(), 50);
        assert_eq!(parse_amount("12.34").unwrap(), 1234);
    }

    // ── row_hash ─────────────────────────────────────────────────────────────

    #[test]
    fn same_row_same_hash() {
        let h1 = row_hash_pub("acc1", "2024-01-01", -5000, "Acme", "");
        let h2 = row_hash_pub("acc1", "2024-01-01", -5000, "Acme", "");
        assert_eq!(h1, h2);
    }

    #[test]
    fn different_date_different_hash() {
        let h1 = row_hash_pub("acc1", "2024-01-01", -5000, "Acme", "");
        let h2 = row_hash_pub("acc1", "2024-01-02", -5000, "Acme", "");
        assert_ne!(h1, h2);
    }

    #[test]
    fn different_account_different_hash() {
        let h1 = row_hash_pub("acc1", "2024-01-01", -5000, "Acme", "");
        let h2 = row_hash_pub("acc2", "2024-01-01", -5000, "Acme", "");
        assert_ne!(h1, h2);
    }

    // ── preview_csv ──────────────────────────────────────────────────────────

    fn write_temp_csv(content: &[u8]) -> NamedTempFile {
        let mut f = NamedTempFile::new().unwrap();
        f.write_all(content).unwrap();
        f
    }

    #[test]
    fn preview_basic_csv() {
        let f = write_temp_csv(b"date,payee,amount\n2024-01-01,Acme,-50.00\n2024-01-02,Shop,-20.00\n");
        let preview = preview_csv(f.path().to_str().unwrap().to_string()).unwrap();
        assert_eq!(preview.headers, vec!["date", "payee", "amount"]);
        assert_eq!(preview.rows.len(), 2);
        assert_eq!(preview.delimiter, ',');
    }

    #[test]
    fn preview_strips_utf8_bom() {
        let mut content = vec![0xEF, 0xBB, 0xBF];
        content.extend_from_slice(b"date,payee,amount\n2024-01-01,Test,-10.00\n");
        let f = write_temp_csv(&content);
        let preview = preview_csv(f.path().to_str().unwrap().to_string()).unwrap();
        assert_eq!(preview.headers[0], "date");
    }

    #[test]
    fn preview_semicolon_delimiter() {
        let f = write_temp_csv(b"date;payee;amount\n2024-01-01;Acme;-50.00\n");
        let preview = preview_csv(f.path().to_str().unwrap().to_string()).unwrap();
        assert_eq!(preview.delimiter, ';');
        assert_eq!(preview.headers, vec!["date", "payee", "amount"]);
    }

    #[test]
    fn preview_limits_to_10_rows() {
        let mut content = String::from("date,payee,amount\n");
        for i in 0..20 {
            content.push_str(&format!("2024-01-{:02},Shop,-{}.00\n", (i % 28) + 1, i + 1));
        }
        let f = write_temp_csv(content.as_bytes());
        let preview = preview_csv(f.path().to_str().unwrap().to_string()).unwrap();
        assert_eq!(preview.rows.len(), 10);
    }

    #[test]
    fn preview_tab_delimiter() {
        let f = write_temp_csv(b"date\tpayee\tamount\n2024-01-01\tAcme\t-50.00\n");
        let preview = preview_csv(f.path().to_str().unwrap().to_string()).unwrap();
        assert_eq!(preview.delimiter, '\t');
    }

    // ── import_csv ───────────────────────────────────────────────────────────

    #[test]
    fn import_debit_is_positive_expense() {
        use crate::commands::import::import_csv_inner;
        use crate::db::migrations::{run_migrations, seed_test_data};
        use crate::models::import::ImportInput;

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_test_data(&conn).unwrap();
        let account_id: String = conn
            .query_row("SELECT id FROM accounts LIMIT 1", [], |r| r.get(0))
            .unwrap();

        let f = write_temp_csv(b"date,payee,amount\n2024-01-01,Acme,-50.00\n2024-01-02,Employer,75.00\n");
        let map = |c: &str| ColumnMapping { csv_column: c.into(), field: c.into() };
        let input = ImportInput {
            file_path: f.path().to_str().unwrap().to_string(),
            account_id,
            mappings: vec![map("date"), map("payee"), map("amount")],
            date_format: "%Y-%m-%d".into(),
            amount_format: "single".into(),
            profile_id: None,
        };
        let result = import_csv_inner(&conn, input).unwrap();
        assert_eq!(result.imported, 2);

        let (amount, kind): (i64, String) = conn
            .query_row(
                "SELECT amount, kind FROM transactions WHERE payee = 'Acme'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((amount, kind.as_str()), (5000, "expense"));

        let (amount, kind): (i64, String) = conn
            .query_row(
                "SELECT amount, kind FROM transactions WHERE payee = 'Employer'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((amount, kind.as_str()), (7500, "income"));
    }

    #[test]
    fn import_decodes_utf16le_bom() {
        use crate::commands::import::import_csv_inner;
        use crate::db::migrations::{run_migrations, seed_test_data};
        use crate::models::import::ImportInput;

        let mut bytes = b"\xFF\xFEd\x00a\x00t\x00e\x00,\x00a\x00m\x00o\x00u\x00n\x00t\x00\n\x00".to_vec();
        for unit in "2024-01-15,-42.99\n".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let f = write_temp_csv(&bytes);
        let path = f.path().to_str().unwrap().to_string();

        let preview = preview_csv(path.clone()).unwrap();
        assert_eq!(preview.headers, vec!["date", "amount"]);
        assert_eq!(preview.rows, vec![vec!["2024-01-15", "-42.99"]]);

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_test_data(&conn).unwrap();
        let account_id: String = conn
            .query_row("SELECT id FROM accounts LIMIT 1", [], |r| r.get(0))
            .unwrap();

        let map = |c: &str| ColumnMapping { csv_column: c.into(), field: c.into() };
        let input = ImportInput {
            file_path: path,
            account_id,
            mappings: vec![map("date"), map("amount")],
            date_format: "%Y-%m-%d".into(),
            amount_format: "single".into(),
            profile_id: None,
        };
        let result = import_csv_inner(&conn, input).unwrap();
        assert_eq!(result.imported, 1);
        assert!(result.errors.is_empty());

        let (date, amount, kind): (String, i64, String) = conn
            .query_row(
                "SELECT date, amount, kind FROM transactions WHERE import_batch_id = ?1",
                [&result.batch_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(date, "2024-01-15");
        assert_eq!(amount, 4299);
        assert_eq!(kind, "expense");
    }

    #[test]
    fn import_rejects_bad_dates() {
        use crate::commands::import::import_csv_inner;
        use crate::db::migrations::{run_migrations, seed_test_data};
        use crate::models::import::ImportInput;

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_test_data(&conn).unwrap();
        let account_id: String = conn
            .query_row("SELECT id FROM accounts LIMIT 1", [], |r| r.get(0))
            .unwrap();
        let initial_tx_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM transactions", [], |r| r.get(0))
            .unwrap();

        let map = |c: &str| ColumnMapping { csv_column: c.into(), field: c.into() };

        // Case 1: 2-digit year "01/15/26" with "%m/%d/%Y" -> row error naming 2-digit vs 4-digit year mismatch
        let f_two_digit = write_temp_csv(b"date,payee,amount\n01/15/26,Coffee,-5.00\n");
        let res_two_digit = import_csv_inner(
            &conn,
            ImportInput {
                file_path: f_two_digit.path().to_str().unwrap().to_string(),
                account_id: account_id.clone(),
                mappings: vec![map("date"), map("payee"), map("amount")],
                date_format: "%m/%d/%Y".into(),
                amount_format: "single".into(),
                profile_id: None,
            },
        )
        .unwrap();
        assert_eq!(res_two_digit.imported, 0);
        assert_eq!(res_two_digit.errors.len(), 1);
        assert_eq!(res_two_digit.errors[0].row, 2);
        assert!(
            res_two_digit.errors[0].message.contains("2-digit")
                && res_two_digit.errors[0].message.contains("4-digit"),
            "unexpected error message: {}",
            res_two_digit.errors[0].message
        );

        let after_two_digit_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM transactions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(after_two_digit_count, initial_tx_count);

        // Case 2: Swapped DD/MM file imported as "%m/%d/%Y" -> whole import rejected, nothing inserted
        let f_swapped = write_temp_csv(
            b"date,payee,amount\n05/01/2024,Tesco,-20.00\n15/01/2024,Rent,-800.00\n",
        );
        let res_swapped = import_csv_inner(
            &conn,
            ImportInput {
                file_path: f_swapped.path().to_str().unwrap().to_string(),
                account_id,
                mappings: vec![map("date"), map("payee"), map("amount")],
                date_format: "%m/%d/%Y".into(),
                amount_format: "single".into(),
                profile_id: None,
            },
        );
        assert!(res_swapped.is_err());

        let after_swapped_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM transactions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(after_swapped_count, initial_tx_count);
    }

    #[test]
    fn import_flips_signs_for_cards_that_list_purchases_as_positive() {
        use crate::commands::import::import_csv_inner;
        use crate::db::migrations::run_migrations;
        use crate::models::import::ImportInput;

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        conn.execute(
            "INSERT INTO accounts (id, name, type, currency_code, opening_balance, sort_order, created_at, updated_at)
             VALUES ('card', 'Card', 'credit_card', 'USD', 0, 0, '', '')",
            [],
        ).unwrap();
        let f = write_temp_csv(b"date,payee,amount\n2027-01-03,Book Nook,18.40\n2027-01-10,Payment,-60.00\n");
        let map = |c: &str| ColumnMapping { csv_column: c.into(), field: c.into() };
        let import = || import_csv_inner(&conn, ImportInput {
            file_path: f.path().to_str().unwrap().into(),
            account_id: "card".into(),
            mappings: vec![map("date"), map("payee"), map("amount")],
            date_format: "%Y-%m-%d".into(),
            amount_format: "single_flipped".into(),
            profile_id: None,
        }).unwrap();

        assert_eq!(import().imported, 2);
        let rows: Vec<(String, String, i64)> = conn
            .prepare("SELECT payee, kind, amount FROM transactions ORDER BY date").unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap()
            .collect::<Result<_, _>>().unwrap();
        assert_eq!(rows, [
            ("Book Nook".into(), "expense".into(), 1840),
            ("Payment".into(), "income".into(), 6000),
        ]);
        assert_eq!(import().duplicates, 2);
    }

    #[test]
    fn import_rejects_debit_credit_without_those_columns() {
        use crate::commands::import::import_csv_inner;
        use crate::models::import::ImportInput;

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::migrations::run_migrations(&conn).unwrap();
        let f = write_temp_csv(b"date,amount\n2027-01-03,-54.20\n");
        let map = |c: &str| ColumnMapping { csv_column: c.into(), field: c.into() };
        let result = import_csv_inner(&conn, ImportInput {
            file_path: f.path().to_str().unwrap().into(),
            account_id: "any".into(),
            mappings: vec![map("date"), map("amount")],
            date_format: "%Y-%m-%d".into(),
            amount_format: "debit_credit".into(),
            profile_id: None,
        });
        assert!(result.is_err());
        assert!(parse_amount("12345678901234567890").is_err());
    }

    #[test]
    fn import_keeps_identical_rows_and_dedupes_reimport() {
        use crate::commands::import::import_csv_inner;
        use crate::db::migrations::{run_migrations, seed_test_data};
        use crate::models::import::ImportInput;

        assert_ne!(
            row_hash_pub("acc1", "2024-01-15", -275, "A|B", "C"),
            row_hash_pub("acc1", "2024-01-15", -275, "A", "B|C"),
        );

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_test_data(&conn).unwrap();
        let account_id: String = conn
            .query_row("SELECT id FROM accounts LIMIT 1", [], |r| r.get(0))
            .unwrap();

        let f = write_temp_csv(
            b"date,payee,amount,description\n2024-01-15,MTA,-2.75,Subway\n2024-01-15,MTA,-2.75,Subway\n",
        );
        let path = f.path().to_str().unwrap().to_string();
        let map = |c: &str| ColumnMapping { csv_column: c.into(), field: c.into() };

        let first = import_csv_inner(
            &conn,
            ImportInput {
                file_path: path.clone(),
                account_id: account_id.clone(),
                mappings: vec![map("date"), map("payee"), map("amount"), map("description")],
                date_format: "%Y-%m-%d".into(),
                amount_format: "single".into(),
                profile_id: None,
            },
        )
        .unwrap();
        assert_eq!(first.imported, 2);
        assert_eq!(first.duplicates, 0);
        assert!(first.errors.is_empty());

        let mta_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM transactions WHERE payee = 'MTA'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(mta_count, 2);

        let second = import_csv_inner(
            &conn,
            ImportInput {
                file_path: path,
                account_id,
                mappings: vec![map("date"), map("payee"), map("amount"), map("description")],
                date_format: "%Y-%m-%d".into(),
                amount_format: "single".into(),
                profile_id: None,
            },
        )
        .unwrap();
        assert_eq!(second.imported, 0);
        assert_eq!(second.duplicates, 2);
        assert!(second.errors.is_empty());

        let mta_count_after: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM transactions WHERE payee = 'MTA'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(mta_count_after, 2);
    }

    #[test]
    fn reimport_creates_no_empty_batch() {
        use crate::commands::import::import_csv_inner;
        use crate::db::migrations::{run_migrations, seed_test_data};
        use crate::models::import::ImportInput;

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_test_data(&conn).unwrap();
        let account_id: String = conn
            .query_row("SELECT id FROM accounts LIMIT 1", [], |r| r.get(0))
            .unwrap();

        let f = write_temp_csv(b"date,payee,amount\n2024-01-15,Acme,-50.00\n");
        let path = f.path().to_str().unwrap().to_string();
        let map = |c: &str| ColumnMapping { csv_column: c.into(), field: c.into() };

        let first = import_csv_inner(
            &conn,
            ImportInput {
                file_path: path.clone(),
                account_id: account_id.clone(),
                mappings: vec![map("date"), map("payee"), map("amount")],
                date_format: "%Y-%m-%d".into(),
                amount_format: "single".into(),
                profile_id: None,
            },
        )
        .unwrap();
        assert_eq!(first.imported, 1);
        assert_eq!(first.duplicates, 0);

        let batch_count_after_first: i64 = conn
            .query_row("SELECT COUNT(*) FROM import_batches", [], |r| r.get(0))
            .unwrap();
        assert_eq!(batch_count_after_first, 1);

        let first_batch_rows: i64 = conn
            .query_row(
                "SELECT row_count FROM import_batches WHERE id = ?1",
                [&first.batch_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(first_batch_rows, 1);

        let second = import_csv_inner(
            &conn,
            ImportInput {
                file_path: path,
                account_id,
                mappings: vec![map("date"), map("payee"), map("amount")],
                date_format: "%Y-%m-%d".into(),
                amount_format: "single".into(),
                profile_id: None,
            },
        )
        .unwrap();
        assert_eq!(second.imported, 0);
        assert_eq!(second.duplicates, 1);

        let batch_count_after_second: i64 = conn
            .query_row("SELECT COUNT(*) FROM import_batches", [], |r| r.get(0))
            .unwrap();
        assert_eq!(batch_count_after_second, 1);

        let empty_batches: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM import_batches WHERE row_count = 0",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(empty_batches, 0);
    }

    #[test]
    fn rollback_refuses_batch_in_completed_reconciliation() {
        use crate::commands::import::rollback_import_inner;
        use crate::db::migrations::run_migrations;
        use crate::error::AppError;

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO accounts (id, name, type, currency_code, opening_balance, sort_order, created_at, updated_at)
             VALUES ('a', 'A', 'checking', 'USD', 0, 0, '', '');
             INSERT INTO reconciliations (id, account_id, statement_date, statement_balance, status, created_at)
             VALUES ('r', 'a', '2026-01-31', 0, 'completed', '2026-02-01T00:00:00+00:00');",
        ).unwrap();
        // Two rows in one batch: the first decides, the second must survive a refusal too.
        let reset = |date: &str, cleared: bool, imported_at: &str| {
            conn.execute_batch("DELETE FROM transactions; DELETE FROM reconciliation_items;").unwrap();
            // A successful rollback removes the batch record; transactions need it back.
            conn.execute(
                "INSERT OR IGNORE INTO import_batches (id, filename, file_hash, account_id, row_count, created_at)
                 VALUES ('b', 'f.csv', 'h', 'a', 2, '')",
                [],
            ).unwrap();
            for (id, date, cleared) in [("t1", date, cleared), ("t2", "2026-03-01", true)] {
                conn.execute(
                    "INSERT INTO transactions (id, account_id, date, amount, kind, is_cleared, import_batch_id, created_at, updated_at)
                     VALUES (?1, 'a', ?2, 100, 'expense', ?3, 'b', ?4, ?4)",
                    rusqlite::params![id, date, cleared, imported_at],
                ).unwrap();
            }
        };
        let remaining = || -> i64 {
            conn.query_row("SELECT COUNT(*) FROM transactions", [], |r| r.get(0)).unwrap()
        };
        let assert_refused = || {
            let err = rollback_import_inner(&conn, "b").unwrap_err();
            assert!(matches!(&err, AppError::Validation(m) if m.contains("completed reconciliation")), "{err}");
            assert_eq!(remaining(), 2);
        };
        let tick = |ticked: bool| {
            conn.execute("INSERT INTO reconciliation_items VALUES ('r', 't1', ?1)", [ticked]).unwrap();
        };
        let before = "2026-01-15T00:00:00+00:00";
        let after = "2026-02-15T00:00:00+00:00";

        // Cleared when the reconciliation was made, so it is part of its balance.
        reset("2026-01-10", true, before);
        assert_refused();

        // Ticked in the reconciliation.
        reset("2026-01-10", false, before);
        tick(true);
        assert_refused();

        // Not counted: listed but not ticked, past the statement date, or imported later.
        for (date, cleared, imported_at) in [
            ("2026-01-10", false, before),
            ("2026-02-10", true, before),
            ("2026-01-10", true, after),
        ] {
            reset(date, cleared, imported_at);
            if !cleared {
                tick(false);
            }
            rollback_import_inner(&conn, "b").unwrap();
            assert_eq!(remaining(), 0);
        }

        // Only completed reconciliations block.
        for status in ["pending", "cancelled"] {
            conn.execute("UPDATE reconciliations SET status = ?1", [status]).unwrap();
            reset("2026-01-10", true, before);
            tick(true);
            rollback_import_inner(&conn, "b").unwrap();
            assert_eq!(remaining(), 0);
        }

        rollback_import_inner(&conn, "no-such-batch").unwrap();
    }

    // ── Recurring bills and bank imports ─────────────────────────────────────

    fn bills_conn() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::migrations::run_migrations(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO accounts (id, name, type, currency_code, opening_balance, sort_order, created_at, updated_at)
             VALUES ('bank', 'Bank', 'checking', 'USD', 0, 0, '', ''), ('card', 'Card', 'credit_card', 'USD', 0, 1, '', '');",
        ).unwrap();
        conn
    }

    fn add_bill(conn: &rusqlite::Connection, kind: &str, amount: i64, frequency: &str, start: &str) {
        crate::commands::recurring::create_recurring_inner(conn, serde_json::from_value(serde_json::json!({
            "accountId": "bank", "payee": "My bill", "amount": amount, "kind": kind, "frequency": frequency,
            "startDate": start, "transferToAccountId": (kind == "transfer").then_some("card"),
        })).unwrap()).unwrap();
    }

    fn generate(conn: &rusqlite::Connection, today: &str) -> i64 {
        crate::commands::recurring::generate_recurring_transactions_inner(conn, today, false).unwrap().generated_count
    }

    /// Import "date,payee,amount" rows. Returns (imported, matched, duplicates) and the batch id.
    fn import_rows(conn: &rusqlite::Connection, account: &str, rows: &str) -> ((usize, usize, usize), String) {
        let f = write_temp_csv(format!("date,payee,amount\n{rows}\n").as_bytes());
        let map = |c: &str| ColumnMapping { csv_column: c.into(), field: c.into() };
        let r = crate::commands::import::import_csv_inner(conn, crate::models::import::ImportInput {
            file_path: f.path().to_str().unwrap().into(),
            account_id: account.into(),
            mappings: vec![map("date"), map("payee"), map("amount")],
            date_format: "%Y-%m-%d".into(),
            amount_format: "single".into(),
            profile_id: None,
        }).unwrap();
        assert!(r.errors.is_empty());
        ((r.imported, r.matched, r.duplicates), r.batch_id)
    }

    /// "account date payee kind amount cleared" for every transaction.
    fn ledger(conn: &rusqlite::Connection) -> Vec<String> {
        conn.prepare(
            "SELECT account_id || ' ' || date || ' ' || payee || ' ' || kind || ' ' || amount || ' ' || is_cleared
             FROM transactions ORDER BY date, account_id, payee").unwrap()
            .query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
    }

    fn next_bill_date(conn: &rusqlite::Connection) -> String {
        conn.query_row("SELECT next_date FROM recurring_transactions", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn imported_row_joins_the_bill_already_recorded() {
        let conn = bills_conn();
        add_bill(&conn, "expense", 1599, "monthly", "2026-01-10");
        assert_eq!(generate(&conn, "2026-01-15"), 1);

        let rows = "2026-01-12,STREAMCO 866,-15.99\n2026-01-12,Cafe,-4.00";
        let (counts, batch) = import_rows(&conn, "bank", rows);
        assert_eq!(counts, (1, 1, 0));
        let bill = "bank 2026-01-12 My bill expense 1599 1";
        assert_eq!(ledger(&conn), ["bank 2026-01-12 Cafe expense 400 1", bill]);
        assert_eq!(import_rows(&conn, "bank", rows).0, (0, 0, 2));

        // Undo removes what the file added and keeps the bill.
        crate::commands::import::rollback_import_inner(&conn, &batch).unwrap();
        assert_eq!(ledger(&conn), ["bank 2026-01-12 My bill expense 1599 0"]);
        assert_eq!(import_rows(&conn, "bank", rows).0, (1, 1, 0));
        assert_eq!(ledger(&conn).len(), 2);
    }

    #[test]
    fn bill_uses_the_row_already_imported() {
        let conn = bills_conn();
        add_bill(&conn, "expense", 1599, "monthly", "2026-01-10");
        let category: String = conn.query_row("SELECT id FROM categories LIMIT 1", [], |r| r.get(0)).unwrap();
        conn.execute("UPDATE recurring_transactions SET category_id = ?1", [&category]).unwrap();

        assert_eq!(import_rows(&conn, "bank", "2026-01-08,STREAMCO,-15.99").0, (0, 1, 0));
        assert_eq!(next_bill_date(&conn), "2026-02-10");
        assert_eq!(generate(&conn, "2026-01-15"), 0);
        assert_eq!(ledger(&conn), ["bank 2026-01-08 STREAMCO expense 1599 1"]);
        let saved: String = conn.query_row("SELECT category_id FROM transactions", [], |r| r.get(0)).unwrap();
        assert_eq!(saved, category);
        assert_eq!(generate(&conn, "2026-02-10"), 1);
    }

    #[test]
    fn different_payments_are_not_matched_to_a_bill() {
        for (account, row) in [
            ("bank", "2026-01-10,Other amount,-16.00"),
            ("bank", "2026-01-10,Refund,15.99"),
            ("bank", "2026-01-16,Too late,-15.99"),
            ("card", "2026-01-10,Other account,-15.99"),
        ] {
            // Bill first, then the import, and the other way around.
            for bill_first in [true, false] {
                let conn = bills_conn();
                add_bill(&conn, "expense", 1599, "monthly", "2026-01-10");
                if bill_first { generate(&conn, "2026-01-15"); }
                assert_eq!(import_rows(&conn, account, row).0, (1, 0, 0), "{row}");
                if !bill_first { assert_eq!(generate(&conn, "2026-01-15"), 1, "{row}"); }
                assert_eq!(ledger(&conn).len(), 2, "{row}");
            }
        }
    }

    #[test]
    fn one_bill_takes_only_one_of_two_equal_rows() {
        for bill_first in [true, false] {
            let conn = bills_conn();
            add_bill(&conn, "expense", 1599, "monthly", "2026-01-10");
            if bill_first { generate(&conn, "2026-01-15"); }
            let (counts, _) = import_rows(&conn, "bank", "2026-01-10,A,-15.99\n2026-01-10,B,-15.99");
            assert_eq!(counts, (1, 1, 0));
            assert_eq!(generate(&conn, "2026-01-15"), 0);
            assert_eq!(ledger(&conn).len(), 2);
        }
    }

    #[test]
    fn weekly_bills_each_take_their_own_row() {
        for bill_first in [true, false] {
            let conn = bills_conn();
            add_bill(&conn, "expense", 1000, "weekly", "2026-01-01");
            if bill_first { assert_eq!(generate(&conn, "2026-01-20"), 3); }
            let rows = "2026-01-03,G,-10.00\n2026-01-10,G,-10.00\n2026-01-17,G,-10.00";
            assert_eq!(import_rows(&conn, "bank", rows).0, (0, 3, 0));
            assert_eq!(next_bill_date(&conn), "2026-01-22");
            assert_eq!(ledger(&conn).len(), 3);
        }
    }

    #[test]
    fn card_payment_is_one_transfer_whichever_file_comes_first() {
        let (bank, card) = ("2026-01-11,CARD PMT,-200.00", "2026-01-12,THANK YOU,200.00");
        for order in [["bill", "bank", "card"], ["bank", "bill", "card"], ["card", "bank", "bill"]] {
            let conn = bills_conn();
            add_bill(&conn, "transfer", 20000, "monthly", "2026-01-10");
            for step in order {
                match step {
                    "bill" => { generate(&conn, "2026-01-15"); }
                    "bank" => assert_eq!(import_rows(&conn, "bank", bank).0, (0, 1, 0), "{order:?}"),
                    _ => assert_eq!(import_rows(&conn, "card", card).0, (0, 1, 0), "{order:?}"),
                }
            }
            let rows: Vec<(String, i64, i64)> = conn.prepare(
                "SELECT account_id, amount, is_cleared FROM transactions WHERE kind = 'transfer' ORDER BY account_id").unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().collect::<Result<_, _>>().unwrap();
            assert_eq!(rows, [("bank".into(), -20000, 1), ("card".into(), 20000, 1)], "{order:?}");
            assert_eq!(ledger(&conn).len(), 2, "{order:?}");
            let groups: i64 = conn.query_row("SELECT COUNT(DISTINCT transfer_group_id) FROM transactions", [], |r| r.get(0)).unwrap();
            assert_eq!(groups, 1);
        }
    }

    #[test]
    fn matching_a_cleared_bill_keeps_its_date() {
        let conn = bills_conn();
        add_bill(&conn, "expense", 1599, "monthly", "2026-01-30");
        generate(&conn, "2026-01-30");
        conn.execute("UPDATE transactions SET is_cleared = 1", []).unwrap();
        assert_eq!(import_rows(&conn, "bank", "2026-02-02,STREAMCO,-15.99").0, (0, 1, 0));
        assert_eq!(ledger(&conn), ["bank 2026-01-30 My bill expense 1599 1"]);
    }

    #[test]
    fn bills_recorded_before_the_upgrade_are_matched_too() {
        let conn = bills_conn();
        add_bill(&conn, "expense", 1599, "monthly", "2026-01-10");
        add_bill(&conn, "transfer", 20000, "monthly", "2026-01-10");
        generate(&conn, "2026-01-15");
        conn.execute("INSERT INTO transactions (id, account_id, date, amount, kind, payee, created_at, updated_at)
                      VALUES ('x', 'bank', '2026-01-10', 500, 'expense', 'Lunch', '', '')", []).unwrap();
        conn.execute_batch("ALTER TABLE transactions DROP COLUMN recurring_id").unwrap();
        crate::db::migrations::run_migrations(&conn).unwrap();

        let linked: i64 = conn.query_row("SELECT COUNT(recurring_id) FROM transactions", [], |r| r.get(0)).unwrap();
        assert_eq!(linked, 3);
        assert_eq!(import_rows(&conn, "bank", "2026-01-11,S,-15.99\n2026-01-11,P,-200.00").0, (0, 2, 0));
        assert_eq!(import_rows(&conn, "card", "2026-01-11,P,200.00").0, (0, 1, 0));
        assert_eq!(ledger(&conn).len(), 4);
    }

    #[test]
    fn preview_and_import_reject_path_traversal() {
        use crate::commands::import::import_csv_inner;
        use crate::error::AppError;
        use crate::models::import::ImportInput;

        let path = "/tmp/../tmp/file.csv".to_string();
        assert!(matches!(preview_csv(path.clone()), Err(AppError::Validation(_))));

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let result = import_csv_inner(&conn, ImportInput {
            file_path: path,
            account_id: "any".into(),
            mappings: vec![],
            date_format: "%Y-%m-%d".into(),
            amount_format: "single".into(),
            profile_id: None,
        });
        assert!(matches!(result, Err(AppError::Validation(_))));
    }

    // Keep ColumnMapping in scope to suppress unused-import warning
    fn _use_mapping() -> ColumnMapping {
        ColumnMapping { csv_column: "x".into(), field: "y".into() }
    }
}
