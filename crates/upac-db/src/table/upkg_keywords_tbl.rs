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
#[welds(table = "upkg_keywords")]
#[welds(BelongsTo(package, UpkgRow, "upkg_id"))]
pub struct UpkgKeywordRow {
    #[welds(primary_key)]
    pub upkg_id: UpkgId,
    pub keyword_name: String,
}

impl MigraTable<UpkgKeywordRow, UpkgKeywordRow> for UpkgKeywordRow {
    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep> {
        let tbl = create_table(Self::table_name())
            .id(|c| c("upkg_id", Type::String))
            .id(|c| c("keyword_name", Type::String));

        Ok(MigrationStep::new(
            format!("create_{}", Self::table_name()).leak(),
            tbl,
        ))
    }

    fn find_self(primary_key: UpkgKeywordRow) -> QueryBuilder<UpkgKeywordRow> {
        UpkgKeywordRow::all()
            .where_col(|col| col.upkg_id.equal(primary_key.upkg_id.clone()))
            .where_col(|col| col.keyword_name.equal(primary_key.keyword_name.clone()))
    }
}

impl Display for UpkgKeywordRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.upkg_id, self.keyword_name)
    }
}
