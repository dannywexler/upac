use welds::{
    WeldsModel,
    migrations::{MigrationStep, TableState, create_table, types::Type},
    query::builder::QueryBuilder,
};

use crate::git::GitRepoId;
use crate::{db_column_types::Ymdh, welds_extras::MigraTable};

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, WeldsModel)]
#[welds(table = "cargo_crates")]
pub struct CrateRow {
    #[welds(primary_key)]
    pub name: String,

    pub all_time_downloads: i64,
    pub category_1: Option<String>,
    pub category_2: Option<String>,
    pub category_3: Option<String>,
    pub category_4: Option<String>,
    pub category_5: Option<String>,
    pub date_created: Ymdh,
    pub date_updated: Ymdh,
    pub description: Option<String>,
    pub documentation: Option<String>,
    pub has_binary: bool,
    pub has_library: bool,
    pub homepage: Option<String>,
    pub keyword_1: Option<String>,
    pub keyword_2: Option<String>,
    pub keyword_3: Option<String>,
    pub keyword_4: Option<String>,
    pub keyword_5: Option<String>,
    pub recent_downloads: i64,
    pub repository_id: Option<GitRepoId>,
    pub version: String,
}

impl MigraTable<CrateRow, String> for CrateRow {
    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep> {
        let tbl = create_table(Self::table_name())
            .id(|c| c("name", Type::String))
            .column(|c| c("all_time_downloads", Type::IntBig))
            .column(|c| c("category_1", Type::String).is_null())
            .column(|c| c("category_2", Type::String).is_null())
            .column(|c| c("category_3", Type::String).is_null())
            .column(|c| c("category_4", Type::String).is_null())
            .column(|c| c("category_5", Type::String).is_null())
            .column(|c| c("date_created", Type::Int))
            .column(|c| c("date_updated", Type::Int))
            .column(|c| c("description", Type::String).is_null())
            .column(|c| c("documentation", Type::String).is_null())
            .column(|c| c("has_binary", Type::Bool))
            .column(|c| c("has_library", Type::Bool))
            .column(|c| c("homepage", Type::String).is_null())
            .column(|c| c("keyword_1", Type::String).is_null())
            .column(|c| c("keyword_2", Type::String).is_null())
            .column(|c| c("keyword_3", Type::String).is_null())
            .column(|c| c("keyword_4", Type::String).is_null())
            .column(|c| c("keyword_5", Type::String).is_null())
            .column(|c| c("recent_downloads", Type::IntBig))
            .column(|c| c("repository_id", Type::String).is_null())
            .column(|c| c("version", Type::String));

        Ok(MigrationStep::new(
            format!("create_{}", Self::table_name()).leak(),
            tbl,
        ))
    }

    fn find_self(primary_key: String) -> QueryBuilder<CrateRow> {
        CrateRow::where_col(|col| col.name.equal(primary_key.clone()))
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, WeldsModel)]
#[welds(table = "cargo_crate_binary_names")]
pub struct CrateNameToBinaryNameRow {
    #[welds(primary_key)]
    pub crate_name: String,
    #[welds(primary_key)]
    pub binary_name: String,
}

impl MigraTable<CrateNameToBinaryNameRow, (String, String)> for CrateNameToBinaryNameRow {
    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep> {
        let tbl = create_table(Self::table_name())
            .id(|c| c("crate_name", Type::String))
            .id(|c| c("binary_name", Type::String));

        Ok(MigrationStep::new(
            format!("create_{}", Self::table_name()).leak(),
            tbl,
        ))
    }

    fn find_self(
        primary_key: (String, String),
    ) -> QueryBuilder<CrateNameToBinaryNameRow> {
        CrateNameToBinaryNameRow::all()
            .where_col(|col| col.crate_name.equal(primary_key.0.clone()))
            .where_col(|col| col.binary_name.equal(primary_key.1.clone()))
    }
}
