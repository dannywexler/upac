use std::fmt::Display;

use welds::{
    WeldsModel,
    migrations::{MigrationStep, TableState, create_table, types::Type},
    query::builder::QueryBuilder,
};

use crate::{db_column_types::Ymdh, table::git_tbl::GitRepoId, welds_extras::MigraTable};

pub const EMPTY_SCOPE: &str = "~";
pub const PM_CARGO: &str = "cargo";

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, WeldsModel)]
#[welds(table = "upkgs")]
pub struct UpkgRow {
    #[welds(primary_key)]
    pub pm: String,
    #[welds(primary_key)]
    pub scope: String,
    #[welds(primary_key)]
    pub name: String,

    pub date_updated: Ymdh,
    pub description: Option<String>,
    pub documentation_url: Option<String>,
    pub homepage_url: Option<String>,
    pub repository_id: Option<GitRepoId>,
    pub version: String,
}

impl MigraTable<UpkgRow, UpkgRowPk> for UpkgRow {
    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep> {
        let tbl = create_table(Self::table_name())
            .id(|c| c("pm", Type::String))
            .id(|c| c("scope", Type::String))
            .id(|c| c("name", Type::String))
            .column(|c| c("date_updated", Type::Int))
            .column(|c| c("description", Type::String).is_null())
            .column(|c| c("documentation_url", Type::String).is_null())
            .column(|c| c("homepage_url", Type::String).is_null())
            .column(|c| c("repository_id", Type::String).is_null())
            .column(|c| c("version", Type::String));

        Ok(MigrationStep::new(
            format!("create_{}", Self::table_name()).leak(),
            tbl,
        ))
    }

    fn find_self(primary_key: UpkgRowPk) -> QueryBuilder<UpkgRow> {
        UpkgRow::all()
            .where_col(|col| col.pm.equal(primary_key.pm.clone()))
            .where_col(|col| col.scope.equal(primary_key.scope.clone()))
            .where_col(|col| col.name.equal(primary_key.name.clone()))
    }
}

#[derive(Debug, Default, Clone)]
pub struct UpkgRowPk {
    pm: String,
    scope: String,
    name: String,
}

impl UpkgRowPk {
    pub fn cargo(crate_name: impl AsRef<str>) -> Self {
        UpkgRowPk {
            pm: PM_CARGO.to_string(),
            scope: EMPTY_SCOPE.to_string(),
            name: crate_name.as_ref().to_string(),
        }
    }
}

impl Display for UpkgRowPk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}/{}", self.pm, self.scope, self.name)
    }
}
