use std::fmt::Display;

use upac_tracing::{AppService, AppSpan, start_child_span};
use welds::{check::Issue, migrations::MigrationFn};

use crate::{
    db_connections::get_primary_db_conn,
    table::{git_tbl::GitRepoRow, upkg_tbl::UpkgRow},
    welds_extras::{MigraTable, TableName},
};

pub const HTTP_PREFIX: &str = "http://";
pub const HTTPS_PREFIX: &str = "https://";

pub const DB_NEWTYPE_COLUMNS: &[(&str, &str)] = &[
    ("GitRepoId", "TEXT"),
    ("UpkgId", "TEXT"),
    ("Ymdh", "INTEGER"),
];

#[derive(Debug)]
pub enum DbOp {
    Get,
    Insert,
    Update,
    Upsert,
}

impl Display for DbOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let msg = match self {
            DbOp::Get => "Get",
            DbOp::Insert => "Insert",
            DbOp::Update => "Update",
            DbOp::Upsert => "Upsert",
        };
        f.write_str(msg)
    }
}

#[derive(Debug)]
pub enum UpsertOutcome {
    Inserted,
    Updated,
    Equal,
}

impl Display for UpsertOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let msg = match self {
            UpsertOutcome::Inserted => "Inserted",
            UpsertOutcome::Updated => "Updated",
            UpsertOutcome::Equal => "Equal",
        };
        f.write_str(msg)
    }
}

pub fn start_db_span(
    db_op: DbOp,
    table_name: TableName,
    span_name: impl AsRef<str>,
) -> AppSpan {
    let sp = start_child_span(
        AppService::Db,
        format!("{} {} {}", db_op, table_name, span_name.as_ref()),
    );
    sp.db_attr("op", db_op.to_string());
    sp.db_attr("table", table_name.to_string());
    sp
}

pub async fn db_sync() {
    let migration_fns: Vec<MigrationFn> =
        vec![GitRepoRow::migration_create, UpkgRow::migration_create];

    println!("Migrating tables...");
    welds::migrations::up(&get_primary_db_conn().await, migration_fns.as_slice())
        .await
        .expect("Can migrate successfully to primary db");

    let all_issues: Vec<Issue> = [
        GitRepoRow::migration_issues().await,
        UpkgRow::migration_issues().await,
    ]
    .concat()
    .into_iter()
    .filter(|issue| !is_newtype_column_issue(issue))
    .collect();

    if !all_issues.is_empty() {
        let issue_count = all_issues.len();

        for issue in all_issues {
            println!("  Issue: {issue}")
        }

        panic!("Found {issue_count} issues while checking table schemas!");
    }
    println!("Migrated successfully");
}

fn is_newtype_column_issue(issue: &Issue) -> bool {
    issue.kind.as_changed().is_some_and(|diff| {
        diff.db_nullable == diff.welds_nullable
            && DB_NEWTYPE_COLUMNS.iter().any(|(rust_type, db_type)| {
                diff.welds_type == *rust_type && diff.db_type == *db_type
            })
    })
}

pub fn normalize_url(url: impl AsRef<str>) -> String {
    url.as_ref()
        .trim()
        .trim_start_matches(HTTP_PREFIX)
        .trim_start_matches(HTTPS_PREFIX)
        .trim_matches('/')
        .trim_end_matches(".git")
        .trim()
        .to_string()
}
