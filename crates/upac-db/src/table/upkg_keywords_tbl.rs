use std::fmt::Display;

use welds::{
    WeldsModel,
    migrations::{MigrationStep, TableState, create_table, types::Type},
    query::builder::QueryBuilder,
};

use crate::welds_extras::MigraTable;

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, WeldsModel)]
#[welds(table = "upkg_keywords")]
pub struct UpkgKeywordRow {
    #[welds(primary_key)]
    pub pm: String,
    #[welds(primary_key)]
    pub scope: String,
    #[welds(primary_key)]
    pub upkg_name: String,
    #[welds(primary_key)]
    pub keyword_name: String,
}

impl Display for UpkgKeywordRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}/{}/{}/{}",
            self.pm, self.scope, self.upkg_name, self.keyword_name
        )
    }
}

impl MigraTable<UpkgKeywordRow, UpkgKeywordRow> for UpkgKeywordRow {
    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep> {
        let tbl = create_table(Self::table_name())
            .id(|c| c("pm", Type::String))
            .id(|c| c("scope", Type::String))
            .id(|c| c("upkg_name", Type::String))
            .id(|c| c("keyword_name", Type::String));

        Ok(MigrationStep::new(
            format!("create_{}", Self::table_name()).leak(),
            tbl,
        ))
    }

    fn find_self(primary_key: UpkgKeywordRow) -> QueryBuilder<UpkgKeywordRow> {
        UpkgKeywordRow::all()
            .where_col(|col| col.pm.equal(primary_key.pm.clone()))
            .where_col(|col| col.scope.equal(primary_key.scope.clone()))
            .where_col(|col| col.upkg_name.equal(primary_key.upkg_name.clone()))
            .where_col(|col| col.keyword_name.equal(primary_key.keyword_name.clone()))
    }
}
