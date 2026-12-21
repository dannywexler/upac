use welds::{
    WeldsModel,
    migrations::{MigrationStep, TableState, create_table, types::Type},
    query::builder::QueryBuilder,
};

use crate::{db_column_types::Ymdh, welds_extras::MigraTable};

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, WeldsModel)]
#[welds(table = "cargo_crates")]
pub struct CargoCrateRow {
    #[welds(primary_key)]
    pub name: String,

    pub all_time_downloads: i64,
    pub date_created: Ymdh,
    pub has_binary: bool,
    pub has_library: bool,
    pub recent_downloads: i64,
}

impl MigraTable<CargoCrateRow, String> for CargoCrateRow {
    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep> {
        let tbl = create_table(Self::table_name())
            .id(|c| c("name", Type::String))
            .column(|c| c("all_time_downloads", Type::IntBig))
            .column(|c| c("date_created", Type::Int))
            .column(|c| c("has_binary", Type::Bool))
            .column(|c| c("has_library", Type::Bool))
            .column(|c| c("recent_downloads", Type::IntBig));

        Ok(MigrationStep::new(
            format!("create_{}", Self::table_name()).leak(),
            tbl,
        ))
    }

    fn find_self(primary_key: String) -> QueryBuilder<CargoCrateRow> {
        CargoCrateRow::where_col(|col| col.name.equal(primary_key.clone()))
    }
}
