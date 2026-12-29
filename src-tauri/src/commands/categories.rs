use rusqlite::Connection;
use tauri::State;
use uuid::Uuid;
use crate::db::DbState;
use crate::error::{AppError, AppResult};
use crate::helpers::timestamps::now_utc;
use crate::models::category::{Category, CategoryGroup, CreateCategoryInput, UpdateCategoryInput};

#[tauri::command]
pub fn get_categories(state: State<DbState>) -> AppResult<Vec<Category>> {
    let conn = state.read_conn.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT c.id, c.name, c.color, c.icon, c.type, c.sort_order, c.is_archived,
                c.group_id, cg.name, c.created_at, c.updated_at
         FROM categories c
         LEFT JOIN category_groups cg ON c.group_id = cg.id
         ORDER BY c.type ASC, c.sort_order ASC, c.name ASC"
    )?;
    let cats = stmt.query_map([], |row| {
        Ok(Category {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?,
            icon: row.get(3)?,
            category_type: row.get(4)?,
            sort_order: row.get(5)?,
            is_archived: row.get::<_, i64>(6)? != 0,
            group_id: row.get(7)?,
            group_name: row.get(8)?,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
        })
    })?
    .collect::<Result<Vec<_>, _>>()?;
    Ok(cats)
}

#[tauri::command]
pub fn create_category(input: CreateCategoryInput, state: State<DbState>) -> AppResult<Category> {
    let conn = state.write_conn.lock().unwrap();
    create_category_inner(&conn, input)
}

fn create_category_inner(conn: &Connection, input: CreateCategoryInput) -> AppResult<Category> {
    // One transaction, so a failed category never leaves a new group behind.
    let tx = conn.unchecked_transaction()?;
    let id = Uuid::new_v4().to_string();
    let now = now_utc();
    let color = input.color.unwrap_or_else(|| "#6366f1".to_string());
    let icon = input.icon.unwrap_or_else(|| "folder".to_string());
    let sort = input.sort_order.unwrap_or(0);
    // Income categories are not grouped.
    let group_id = match input.new_group_name {
        _ if input.category_type == "income" => None,
        Some(name) => Some(create_category_group_inner(&tx, &name)?.id),
        None => input.group_id,
    };
    let group_name = group_id.as_deref().map(|gid| group_name_of(&tx, gid)).transpose()?;

    tx.execute(
        "INSERT INTO categories (id, name, color, icon, type, sort_order, is_archived, group_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?9)",
        rusqlite::params![id, input.name, color, icon, input.category_type, sort, group_id, now, now],
    )?;
    tx.commit()?;

    Ok(Category {
        id,
        name: input.name,
        color,
        icon,
        category_type: input.category_type,
        sort_order: sort,
        is_archived: false,
        group_id,
        group_name,
        created_at: now.clone(),
        updated_at: now,
    })
}

#[tauri::command]
pub fn update_category(id: String, input: UpdateCategoryInput, state: State<DbState>) -> AppResult<Category> {
    let conn = state.write_conn.lock().unwrap();
    update_category_inner(&conn, id, input)
}

pub(crate) fn update_category_inner(
    conn: &rusqlite::Connection,
    id: String,
    input: UpdateCategoryInput,
) -> AppResult<Category> {
    let now = now_utc();

    let current = conn.query_row(
        "SELECT name, color, icon, type, sort_order, is_archived, group_id FROM categories WHERE id = ?1",
        [&id],
        |row| Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, i64>(4)?,
            row.get::<_, i64>(5)?,
            row.get::<_, Option<String>>(6)?,
        )),
    ).map_err(|_| AppError::NotFound(format!("category {id}")))?;

    let name = input.name.unwrap_or(current.0);
    let color = input.color.unwrap_or(current.1);
    let icon = input.icon.unwrap_or(current.2);
    let was_income = current.3 == "income";
    let category_type = input.category_type.unwrap_or(current.3);
    let sort = input.sort_order.unwrap_or(current.4);
    let archived = input.is_archived.map(|b| b as i64).unwrap_or(current.5);
    let tx = conn.unchecked_transaction()?;
    let group_id = if category_type == "income" {
        // Income categories are not grouped: changing to income clears the group.
        if was_income { current.6 } else { None }
    } else if let Some(name) = input.new_group_name {
        Some(create_category_group_inner(&tx, &name)?.id)
    } else {
        match input.group_id {
            Some(gid) => gid,     // explicit set (Some(id)) or clear (None)
            None => current.6,    // not provided — keep current
        }
    };

    tx.execute(
        "UPDATE categories SET name=?1, color=?2, icon=?3, type=?4, sort_order=?5, is_archived=?6, group_id=?7, updated_at=?8 WHERE id=?9",
        rusqlite::params![name, color, icon, category_type, sort, archived, group_id, now, id],
    )?;
    tx.commit()?;

    let (created_at, group_name): (String, Option<String>) = conn.query_row(
        "SELECT c.created_at, cg.name FROM categories c LEFT JOIN category_groups cg ON c.group_id = cg.id WHERE c.id = ?1",
        [&id], |r| Ok((r.get(0)?, r.get(1)?))
    ).map_err(|_| AppError::NotFound(format!("category {id}")))?;

    Ok(Category {
        id,
        name,
        color,
        icon,
        category_type,
        sort_order: sort,
        is_archived: archived != 0,
        group_id,
        group_name,
        created_at,
        updated_at: now,
    })
}

#[tauri::command]
pub fn delete_category(id: String, state: State<DbState>) -> AppResult<()> {
    let conn = state.write_conn.lock().unwrap();

    let exists: bool = conn.query_row(
        "SELECT COUNT(*) FROM categories WHERE id = ?1", [&id], |r| r.get::<_, i64>(0)
    ).map(|c| c > 0).unwrap_or(false);

    if !exists {
        return Err(AppError::NotFound(format!("category {id}")));
    }

    // ON DELETE SET NULL — transactions become uncategorized automatically
    conn.execute("DELETE FROM categories WHERE id = ?1", [&id])?;

    Ok(())
}

// ── Category groups ──────────────────────────────────────────────

#[tauri::command]
pub fn get_category_groups(state: State<DbState>) -> AppResult<Vec<CategoryGroup>> {
    let conn = state.read_conn.lock().unwrap();
    get_category_groups_inner(&conn)
}

fn get_category_groups_inner(conn: &Connection) -> AppResult<Vec<CategoryGroup>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, sort_order, created_at, updated_at
         FROM category_groups ORDER BY sort_order, name",
    )?;
    let groups = stmt
        .query_map([], |row| {
            Ok(CategoryGroup {
                id: row.get(0)?,
                name: row.get(1)?,
                sort_order: row.get(2)?,
                created_at: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(groups)
}

#[tauri::command]
pub fn create_category_group(name: String, state: State<DbState>) -> AppResult<CategoryGroup> {
    let conn = state.write_conn.lock().unwrap();
    create_category_group_inner(&conn, &name)
}

fn create_category_group_inner(conn: &Connection, name: &str) -> AppResult<CategoryGroup> {
    let name = checked_group_name(conn, name, None)?;
    let id = Uuid::new_v4().to_string();
    let now = now_utc();
    let sort_order: i64 = conn.query_row(
        "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM category_groups",
        [],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO category_groups (id, name, sort_order, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        rusqlite::params![id, name, sort_order, now],
    )?;
    Ok(CategoryGroup { id, name, sort_order, created_at: now.clone(), updated_at: now })
}

#[tauri::command]
pub fn rename_category_group(id: String, name: String, state: State<DbState>) -> AppResult<CategoryGroup> {
    let conn = state.write_conn.lock().unwrap();
    rename_category_group_inner(&conn, &id, &name)
}

fn rename_category_group_inner(conn: &Connection, id: &str, name: &str) -> AppResult<CategoryGroup> {
    let name = checked_group_name(conn, name, Some(id))?;
    conn.execute(
        "UPDATE category_groups SET name = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![name, now_utc(), id],
    )?;
    get_category_groups_inner(conn)?
        .into_iter()
        .find(|g| g.id == id)
        .ok_or_else(|| AppError::NotFound(format!("category group {id}")))
}

#[tauri::command]
pub fn delete_category_group(id: String, state: State<DbState>) -> AppResult<()> {
    let conn = state.write_conn.lock().unwrap();
    delete_category_group_inner(&conn, &id)
}

/// The group's categories are kept and become ungrouped.
fn delete_category_group_inner(conn: &Connection, id: &str) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    // Cleared here too, as ON DELETE SET NULL only works with foreign keys on.
    tx.execute("UPDATE categories SET group_id = NULL WHERE group_id = ?1", [id])?;
    if tx.execute("DELETE FROM category_groups WHERE id = ?1", [id])? == 0 {
        return Err(AppError::NotFound(format!("category group {id}")));
    }
    tx.commit()?;
    Ok(())
}

/// Trimmed name, if it is not empty and no other group has it in any letter case.
fn checked_group_name(conn: &Connection, name: &str, own_id: Option<&str>) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::Validation("Group name is required".into()));
    }
    // Compared here because SQLite only folds the case of ASCII letters.
    let wanted = name.to_lowercase();
    let taken = get_category_groups_inner(conn)?
        .into_iter()
        .find(|g| Some(g.id.as_str()) != own_id && g.name.to_lowercase() == wanted);
    match taken {
        Some(g) => Err(AppError::Validation(format!("A group named \"{}\" already exists", g.name))),
        None => Ok(name.to_string()),
    }
}

fn group_name_of(conn: &Connection, id: &str) -> AppResult<String> {
    conn.query_row("SELECT name FROM category_groups WHERE id = ?1", [id], |r| r.get(0))
        .map_err(|_| AppError::NotFound(format!("category group {id}")))
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::run_migrations;
    use rusqlite::Connection;
    use serde_json::json;

    #[test]
    fn group_id_null_clears_and_missing_keeps() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        let (id, group): (String, String) = conn.query_row(
            "SELECT id, group_id FROM categories WHERE name = 'Food'", [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ).unwrap();
        let update = |input| {
            update_category_inner(&conn, id.clone(), serde_json::from_value(input).unwrap()).unwrap()
        };

        assert_eq!(update(json!({"name": "Meals"})).group_id, Some(group));
        assert_eq!(update(json!({"groupId": null})).group_id, None);
    }

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        run_migrations(&conn).unwrap();
        conn
    }

    fn names(conn: &Connection) -> Vec<String> {
        get_category_groups_inner(conn).unwrap().into_iter().map(|g| g.name).collect()
    }

    fn create(conn: &Connection, input: serde_json::Value) -> AppResult<Category> {
        create_category_inner(conn, serde_json::from_value(input).unwrap())
    }

    fn group_of(conn: &Connection, category: &str) -> Option<String> {
        conn.query_row("SELECT group_id FROM categories WHERE name = ?1", [category], |r| r.get(0))
            .unwrap()
    }

    const DEFAULTS: [&str; 4] = ["Essentials", "Lifestyle", "Savings & Goals", "Income"];

    #[test]
    fn get_category_groups_follows_sort_order() {
        let conn = db();
        assert_eq!(names(&conn), DEFAULTS);
        conn.execute("UPDATE category_groups SET sort_order = 9 WHERE name = 'Essentials'", []).unwrap();
        assert_eq!(names(&conn), ["Lifestyle", "Savings & Goals", "Income", "Essentials"]);
    }

    #[test]
    fn create_category_group_trims_and_goes_last() {
        let conn = db();
        let group = create_category_group_inner(&conn, "  Pets  ").unwrap();
        assert_eq!((group.name.as_str(), group.sort_order), ("Pets", 4));
        assert_eq!(names(&conn).last().unwrap(), "Pets");
    }

    #[test]
    fn create_category_group_rejects_empty_and_duplicate_names() {
        let conn = db();
        create_category_group_inner(&conn, "Über").unwrap();
        for (name, message) in [
            ("   ", "Group name is required"),
            (" essentials ", "A group named \"Essentials\" already exists"),
            ("üBER", "A group named \"Über\" already exists"),
        ] {
            let error = create_category_group_inner(&conn, name).unwrap_err().to_string();
            assert!(error.contains(message), "{error}");
        }
        assert_eq!(names(&conn).len(), 5);
    }

    #[test]
    fn rename_category_group_checks_the_name() {
        let conn = db();
        let id = get_category_groups_inner(&conn).unwrap()[0].id.clone();
        // Only the letter case of its own name may match.
        assert_eq!(rename_category_group_inner(&conn, &id, " ESSENTIALS ").unwrap().name, "ESSENTIALS");
        assert!(rename_category_group_inner(&conn, &id, "lifestyle").is_err());
        assert!(rename_category_group_inner(&conn, &id, " ").is_err());
        assert!(rename_category_group_inner(&conn, "missing", "New").is_err());
        assert_eq!(names(&conn)[0], "ESSENTIALS");
    }

    #[test]
    fn delete_category_group_keeps_categories_as_ungrouped() {
        for foreign_keys in ["ON", "OFF"] {
            let conn = db();
            conn.execute_batch(&format!("PRAGMA foreign_keys={foreign_keys};")).unwrap();
            let count = || conn.query_row("SELECT COUNT(*) FROM categories", [], |r| r.get::<_, i64>(0)).unwrap();
            let before = count();
            let id = group_of(&conn, "Food").unwrap();

            delete_category_group_inner(&conn, &id).unwrap();

            assert_eq!(count(), before);
            assert_eq!(group_of(&conn, "Food"), None);
            assert!(group_of(&conn, "Shopping").is_some());
            assert_eq!(names(&conn).len(), 3);
            assert!(delete_category_group_inner(&conn, &id).is_err());
        }
    }

    #[test]
    fn create_category_takes_a_group() {
        let conn = db();
        let id = get_category_groups_inner(&conn).unwrap()[1].id.clone();
        let cat = create(&conn, json!({"name": "Pets", "type": "expense", "groupId": id})).unwrap();
        assert_eq!((cat.group_id, cat.group_name.as_deref()), (Some(id.clone()), Some("Lifestyle")));
        assert_eq!(group_of(&conn, "Pets"), Some(id));

        let plain = create(&conn, json!({"name": "Misc", "type": "expense"})).unwrap();
        assert_eq!((plain.group_id, plain.group_name), (None, None));
        assert!(create(&conn, json!({"name": "Bad", "type": "expense", "groupId": "missing"})).is_err());
    }

    #[test]
    fn create_category_with_a_new_group_is_all_or_nothing() {
        let conn = db();
        let cat = create(&conn, json!({"name": "Vet", "type": "expense", "newGroupName": " Pets "})).unwrap();
        assert_eq!(cat.group_name.as_deref(), Some("Pets"));
        assert_eq!(group_of(&conn, "Vet"), cat.group_id);

        // The category name is taken, so the new group must not stay.
        assert!(create(&conn, json!({"name": "Food", "type": "expense", "newGroupName": "Stray"})).is_err());
        assert!(!names(&conn).contains(&"Stray".to_string()));
    }

    #[test]
    fn income_categories_are_not_grouped() {
        let conn = db();
        let id = get_category_groups_inner(&conn).unwrap()[0].id.clone();
        let cat = create(&conn, json!({"name": "Tips", "type": "income", "groupId": id, "newGroupName": "No"})).unwrap();
        assert_eq!(cat.group_id, None);
        assert_eq!(names(&conn), DEFAULTS);

        let food: String = conn.query_row("SELECT id FROM categories WHERE name = 'Food'", [], |r| r.get(0)).unwrap();
        let updated = update_category_inner(
            &conn, food, serde_json::from_value(json!({"type": "income"})).unwrap(),
        ).unwrap();
        assert_eq!((updated.group_id, updated.group_name), (None, None));
    }

    #[test]
    fn update_category_with_a_new_group_is_all_or_nothing() {
        let conn = db();
        let food: String = conn.query_row("SELECT id FROM categories WHERE name = 'Food'", [], |r| r.get(0)).unwrap();
        let update = |input| update_category_inner(&conn, food.clone(), serde_json::from_value(input).unwrap());

        assert!(update(json!({"name": "Housing", "newGroupName": "Stray"})).is_err());
        assert_eq!(names(&conn), DEFAULTS);

        let updated = update(json!({"newGroupName": "Pets"})).unwrap();
        assert_eq!(updated.group_name.as_deref(), Some("Pets"));
        assert_eq!(group_of(&conn, "Food"), updated.group_id);
    }
}
