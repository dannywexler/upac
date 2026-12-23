use std::fmt::Display;

use welds::{
    WeldsModel,
    migrations::{MigrationStep, TableState, create_table, types::Type},
    query::builder::QueryBuilder,
};

use crate::{
    table::upkg_tbl::{UpkgId, UpkgRow},
    welds_extras::MigraTable,
};

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, WeldsModel)]
#[welds(table = "upkg_binaries")]
#[welds(BelongsTo(package, UpkgRow, "upkg_id"))]
pub struct UpkgBinaryRow {
    pub upkg_id: UpkgId,
    #[welds(primary_key)]
    pub binary_name: String,
}

impl MigraTable<UpkgBinaryRow, UpkgBinaryRow> for UpkgBinaryRow {
    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep> {
        let tbl = create_table(Self::table_name())
            .id(|c| c("upkg_id", Type::String))
            .id(|c| c("binary_name", Type::String));

        Ok(MigrationStep::new(
            format!("create_{}", Self::table_name()).leak(),
            tbl,
        ))
    }

    fn find_self(primary_key: UpkgBinaryRow) -> QueryBuilder<UpkgBinaryRow> {
        UpkgBinaryRow::all()
            .where_col(|col| col.upkg_id.equal(primary_key.upkg_id.clone()))
            .where_col(|col| col.binary_name.equal(primary_key.binary_name.clone()))
    }
}

impl Display for UpkgBinaryRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.upkg_id, self.binary_name)
    }
}
