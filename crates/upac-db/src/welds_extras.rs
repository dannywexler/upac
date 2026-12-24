#![allow(async_fn_in_trait)]

use std::fmt::{Debug, Display};
use welds::{
    Row, TransactStart, WeldsError,
    check::Issue,
    migrations::{MigrationStep, TableState},
    model_traits::{
        ColumnDefaultCheck, HasSchema, PrimaryKeyValue, TableColumns, TableInfo,
        UpdateFromRow, WriteToArgs,
        hooks::{
            AfterCreate, AfterDelete, AfterUpdate, BeforeCreate, BeforeDelete,
            BeforeUpdate,
        },
    },
    query::{builder::QueryBuilder, clause::ClauseColVal},
    state::DbState,
};

use crate::{
    DB_NEWTYPE_COLUMNS, DbOp, UpsertOutcome,
    db_connections::{get_primary_db_conn, get_read_db_conn, get_replica_db_conn},
    start_db_span,
};

pub struct TableName(String);

impl Display for TableName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

pub trait MigraTable<Tbl>
where
    Tbl: HasSchema
        + AfterCreate
        + AfterDelete
        + AfterUpdate
        + BeforeCreate
        + BeforeDelete
        + BeforeUpdate
        + Clone
        + ColumnDefaultCheck
        + Debug
        + PartialEq
        + PrimaryKeyValue
        + Send
        + TryFrom<Row>
        + UpdateFromRow
        + WriteToArgs,
    <Tbl as HasSchema>::Schema: TableInfo + TableColumns,
    WeldsError: From<<Tbl as TryFrom<Row>>::Error>,
{
    fn table_id() -> String {
        <Tbl::Schema>::identifier().join(".")
    }

    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep>;

    async fn migration_issues() -> Vec<Issue> {
        let primary_issues = welds::check::schema::<Tbl>(&get_primary_db_conn().await)
            .await
            .unwrap_or_else(|welds_err| {
                panic!(
                    "Must be able to check issues for table {}\n{welds_err}",
                    Self::table_id()
                )
            });
        if !primary_issues.is_empty() {
            return primary_issues;
        }
        if let Some(replica_conn) = get_replica_db_conn().await {
            return welds::check::schema::<Tbl>(&replica_conn)
                .await
                .unwrap_or_else(|welds_err| {
                    panic!(
                        "Must be able to check issues for table {}\n{welds_err}",
                        Self::table_id()
                    )
                });
        }
        Vec::new()
    }
}

pub trait CrudTable<Tbl>
where
    Tbl: HasSchema
        + AfterCreate
        + AfterDelete
        + AfterUpdate
        + BeforeCreate
        + BeforeDelete
        + BeforeUpdate
        + Clone
        + ColumnDefaultCheck
        + Debug
        + PartialEq
        + PrimaryKeyValue
        + Send
        + TryFrom<Row>
        + UpdateFromRow
        + WriteToArgs,
    <Tbl as HasSchema>::Schema: TableInfo + TableColumns,
    <Tbl as PrimaryKeyValue>::PrimaryKeyType: Clone + Display,
    WeldsError: From<<Tbl as TryFrom<Row>>::Error>,
{
    fn table_name() -> TableName {
        TableName(<Tbl::Schema>::identifier().join("."))
    }

    fn primary_key_column() -> String {
        <Tbl::Schema>::primary_keys()[0].name().to_string()
    }

    fn all_text_search_columns() -> Vec<String> {
        let newtype_text_columns: Vec<_> = DB_NEWTYPE_COLUMNS
            .iter()
            .filter(|item| item.1 == "TEXT")
            .map(|item| item.0)
            .collect();

        <Tbl::Schema>::select_columns()
            .into_iter()
            .filter(|item| {
                let rt = item.rust_type();
                rt == "String" || newtype_text_columns.contains(&rt)
            })
            .map(|item| item.name().to_string())
            .collect()
    }

    fn skip_text_search_columns() -> Vec<String> {
        Vec::new()
    }

    fn find_self(
        primary_key: <Tbl as PrimaryKeyValue>::PrimaryKeyType,
    ) -> QueryBuilder<Tbl>;

    async fn get(
        primary_key: <Tbl as PrimaryKeyValue>::PrimaryKeyType,
    ) -> Result<Option<DbState<Tbl>>, WeldsError> {
        let span = start_db_span(
            DbOp::Get,
            Self::table_name(),
            format!(
                "row with {} {}",
                Self::primary_key_column(),
                primary_key.clone()
            ),
        );
        span.db_primary_key(Self::primary_key_column(), primary_key.clone());

        Self::find_self(primary_key)
            .fetch_one_optional(&get_read_db_conn().await)
            .await
    }

    async fn insert(new_item: impl Into<Tbl>) -> Result<(), WeldsError> {
        let new_item = new_item.into();
        let span = start_db_span(
            DbOp::Insert,
            Self::table_name(),
            format!(
                "row with {} {}",
                Self::primary_key_column(),
                new_item.primary_key_value()
            ),
        );
        span.db_primary_key(Self::primary_key_column(), new_item.primary_key_value());

        DbState::new_uncreated(new_item.clone())
            .save(&get_primary_db_conn().await)
            .await?;

        if let Some(rep_conn) = get_replica_db_conn().await {
            return DbState::new_uncreated(new_item).save(&rep_conn).await;
        }

        Ok(())
    }

    async fn update(existing_item: impl Into<Tbl>) -> Result<(), WeldsError> {
        let existing_item = existing_item.into();
        let span = start_db_span(
            DbOp::Update,
            Self::table_name(),
            format!(
                "row with {} {}",
                Self::primary_key_column(),
                existing_item.primary_key_value()
            ),
        );
        span.db_primary_key(
            Self::primary_key_column(),
            existing_item.primary_key_value(),
        );

        let primary_client = get_primary_db_conn().await;
        let primary_txn = primary_client.begin().await.map_err(WeldsError::Database)?;

        DbState::db_loaded(existing_item.clone())
            .delete(&primary_txn)
            .await?;
        DbState::new_uncreated(existing_item.clone())
            .save(&primary_txn)
            .await?;
        primary_txn.commit().await?;

        if let Some(rep_client) = get_replica_db_conn().await {
            let rep_txn = rep_client.begin().await.map_err(WeldsError::Database)?;
            DbState::db_loaded(existing_item.clone())
                .delete(&rep_txn)
                .await?;
            DbState::new_uncreated(existing_item.clone())
                .save(&rep_txn)
                .await?;
            rep_txn.commit().await?;
        }

        Ok(())
    }

    async fn upsert(row: impl Into<Tbl>) -> Result<UpsertOutcome, WeldsError> {
        let attr_key = "upsert.outcome";
        let row = row.into();
        let span = start_db_span(
            DbOp::Upsert,
            Self::table_name(),
            format!(
                "row with {} {}",
                Self::primary_key_column(),
                row.primary_key_value()
            ),
        );
        span.db_primary_key(Self::primary_key_column(), row.primary_key_value());

        if let Some(existing_row) = Self::get(row.primary_key_value()).await? {
            if row == existing_row.into_inner() {
                let outcome = UpsertOutcome::Equal;
                span.db_attr(attr_key, outcome.to_string());
                return Ok(outcome);
            } else {
                Self::update(row).await?;
                let outcome = UpsertOutcome::Updated;
                span.db_attr(attr_key, outcome.to_string());
                return Ok(outcome);
            }
        }

        Self::insert(row).await?;
        let outcome = UpsertOutcome::Inserted;
        span.db_attr(attr_key, outcome.to_string());
        Ok(outcome)
    }
}

pub trait OrderableNewType<T> {
    fn gt(self, v: T) -> Box<ClauseColVal<T>>;
    fn lt(self, v: T) -> Box<ClauseColVal<T>>;
}

macro_rules! numeric_newtype_column {
    ($name:ident, $inner:ty) => {
        #[derive(
            Debug,
            Default,
            Clone,
            Copy,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            serde::Serialize,
            serde::Deserialize,
            sqlx::Type,
        )]
        #[sqlx(transparent)]
        pub struct $name($inner);

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0.to_string())
            }
        }

        impl $crate::welds_extras::OrderableNewType<$name>
            for ::welds::query::clause::Basic<$name>
        {
            fn gt(self, v: $name) -> Box<::welds::query::clause::ClauseColVal<$name>> {
                use ::welds::query::clause::{AsFieldName, Numeric};
                Numeric::<$name>::new(self.colname(), self.fieldname()).gt(v)
            }

            fn lt(self, v: $name) -> Box<::welds::query::clause::ClauseColVal<$name>> {
                use ::welds::query::clause::{AsFieldName, Numeric};
                Numeric::<$name>::new(self.colname(), self.fieldname()).lt(v)
            }
        }
    };
}

pub(crate) use numeric_newtype_column;
