use std::fmt::Display;

use serde::Serialize;
use welds::{
    WeldsModel,
    migrations::{MigrationStep, TableState, create_table, types::Type},
    model_traits::PrimaryKeyValue,
    query::builder::QueryBuilder,
};

use crate::{
    db_column_types::Ymdh,
    table::git_tbl::{GitRepoId, GitRepoRow},
    welds_extras::{CrudTable, MigraTable},
};

const ID_DELIMETER: &str = ":";

#[derive(
    Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, sqlx::Type,
)]
#[sqlx(transparent)]
pub struct UpkgId(String);

impl UpkgId {
    pub fn cargo(crate_name: impl AsRef<str>) -> Self {
        UpkgId(format!("cargo{ID_DELIMETER}{}", crate_name.as_ref()))
    }

    pub fn pkg_name(&self) -> String {
        self.0
            .rsplit_once(ID_DELIMETER)
            .iter()
            .next_back()
            .expect("Must have last piece")
            .1
            .to_string()
    }
}

impl Display for UpkgId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(
    Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, WeldsModel,
)]
#[welds(table = "upkgs")]
#[welds(BelongsTo(git_repo, GitRepoRow, "repository_id"))]
pub struct UpkgRow {
    #[welds(primary_key)]
    pub upkg_id: UpkgId,

    pub binary_01: Option<String>,
    pub binary_02: Option<String>,
    pub binary_03: Option<String>,
    pub binary_04: Option<String>,
    pub binary_05: Option<String>,
    pub binary_06: Option<String>,
    pub binary_07: Option<String>,
    pub binary_08: Option<String>,
    pub binary_09: Option<String>,
    pub binary_10: Option<String>,
    pub date_created: Option<Ymdh>,
    pub date_updated: Ymdh,
    pub description: Option<String>,
    pub documentation_url: Option<String>,
    pub has_binary: bool,
    pub homepage_url: Option<String>,
    pub is_library: bool,
    pub keyword_01: Option<String>,
    pub keyword_02: Option<String>,
    pub keyword_03: Option<String>,
    pub keyword_04: Option<String>,
    pub keyword_05: Option<String>,
    pub keyword_06: Option<String>,
    pub keyword_07: Option<String>,
    pub keyword_08: Option<String>,
    pub keyword_09: Option<String>,
    pub keyword_10: Option<String>,
    pub repository_id: Option<GitRepoId>,
    pub version: String,

    // Cargo-specific columns
    pub cargo_all_time_downloads: Option<i64>,
    pub cargo_recent_downloads: Option<i64>,
}

impl MigraTable<UpkgRow> for UpkgRow {
    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep> {
        let tbl = create_table(Self::table_name())
            .id(|c| c("upkg_id", Type::String))
            .column(|c| c("binary_01", Type::String).is_null())
            .column(|c| c("binary_02", Type::String).is_null())
            .column(|c| c("binary_03", Type::String).is_null())
            .column(|c| c("binary_04", Type::String).is_null())
            .column(|c| c("binary_05", Type::String).is_null())
            .column(|c| c("binary_06", Type::String).is_null())
            .column(|c| c("binary_07", Type::String).is_null())
            .column(|c| c("binary_08", Type::String).is_null())
            .column(|c| c("binary_09", Type::String).is_null())
            .column(|c| c("binary_10", Type::String).is_null())
            .column(|c| c("date_created", Type::Int).is_null())
            .column(|c| c("date_updated", Type::Int))
            .column(|c| c("description", Type::String).is_null())
            .column(|c| c("documentation_url", Type::String).is_null())
            .column(|c| c("has_binary", Type::Bool))
            .column(|c| c("homepage_url", Type::String).is_null())
            .column(|c| c("is_library", Type::Bool))
            .column(|c| c("keyword_01", Type::String).is_null())
            .column(|c| c("keyword_02", Type::String).is_null())
            .column(|c| c("keyword_03", Type::String).is_null())
            .column(|c| c("keyword_04", Type::String).is_null())
            .column(|c| c("keyword_05", Type::String).is_null())
            .column(|c| c("keyword_06", Type::String).is_null())
            .column(|c| c("keyword_07", Type::String).is_null())
            .column(|c| c("keyword_08", Type::String).is_null())
            .column(|c| c("keyword_09", Type::String).is_null())
            .column(|c| c("keyword_10", Type::String).is_null())
            .column(|c| c("repository_id", Type::String).is_null())
            .column(|c| c("version", Type::String))
            .column(|c| c("cargo_all_time_downloads", Type::IntBig).is_null())
            .column(|c| c("cargo_recent_downloads", Type::IntBig).is_null());

        Ok(MigrationStep::new(
            format!("create_{}", Self::table_name()).leak(),
            tbl,
        ))
    }
}

impl CrudTable<UpkgRow> for UpkgRow {
    fn find_self(
        primary_key: <UpkgRow as PrimaryKeyValue>::PrimaryKeyType,
    ) -> QueryBuilder<UpkgRow> {
        UpkgRow::where_col(|c| c.upkg_id.equal(primary_key.clone()))
    }
}
