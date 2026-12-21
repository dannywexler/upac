use welds::{check::Issue, migrations::MigrationFn};

use crate::{
    cargo::CargoCrateRow,
    git::GitRepoRow,
    upkg::UpkgRow,
    upkg_binaries::UpkgBinaryRow,
    upkg_keywords::UpkgKeywordRow,
    welds_extras::{MigraTable, get_primary_db_conn},
};

pub mod cargo;
pub mod db_column_types;
pub mod git;
pub mod upkg;
pub mod upkg_binaries;
pub mod upkg_keywords;
pub mod welds_extras;

pub const HTTP_PREFIX: &str = "http://";
const HTTPS_PREFIX: &str = "https://";

const DB_NEWTYPE_COLUMNS: &[(&str, &str)] = &[("Ymdh", "INTEGER"), ("GitRepoId", "TEXT")];

pub async fn db_sync() {
    let migration_fns: Vec<MigrationFn> = vec![
        CargoCrateRow::migration_create,
        GitRepoRow::migration_create,
        UpkgBinaryRow::migration_create,
        UpkgKeywordRow::migration_create,
        UpkgRow::migration_create,
    ];

    println!("Migrating tables...");
    welds::migrations::up(&get_primary_db_conn().await, migration_fns.as_slice())
        .await
        .expect("Can migrate successfully to primary db");

    let all_issues: Vec<Issue> = [
        CargoCrateRow::migration_issues().await,
        GitRepoRow::migration_issues().await,
        UpkgBinaryRow::migration_issues().await,
        UpkgKeywordRow::migration_issues().await,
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
