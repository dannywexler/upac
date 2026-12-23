#![allow(async_fn_in_trait)]

use serde::Serialize;
use std::fmt::Debug;
use welds::{
    Row, WeldsError,
    check::Issue,
    migrations::{MigrationStep, TableState},
    model_traits::{
        ColumnDefaultCheck, HasSchema, PrimaryKeyValue, TableColumns, TableInfo,
        UpdateFromRow, WriteToArgs,
        hooks::{AfterCreate, AfterUpdate, BeforeCreate, BeforeUpdate},
    },
    query::{builder::QueryBuilder, clause::ClauseColVal},
    state::DbState,
};

use crate::db_connections::{get_primary_db_conn, get_read_db_conn, get_replica_db_conn};

pub trait MigraTable<Tbl>
where
    Tbl: HasSchema
        + AfterCreate
        + AfterUpdate
        + BeforeCreate
        + BeforeUpdate
        + Clone
        + ColumnDefaultCheck
        + Debug
        + PartialEq
        + Serialize
        + PrimaryKeyValue
        + Send
        + TryFrom<Row>
        + UpdateFromRow
        + WriteToArgs,
    <Tbl as HasSchema>::Schema: TableInfo + TableColumns,
    WeldsError: From<<Tbl as TryFrom<Row>>::Error>,
{
    fn table_name() -> String {
        <Tbl::Schema>::identifier().join(".")
    }

    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep>;

    async fn migration_issues() -> Vec<Issue> {
        let primary_issues = welds::check::schema::<Tbl>(&get_primary_db_conn().await)
            .await
            .unwrap_or_else(|welds_err| {
                panic!(
                    "Must be able to check issues for table {}\n{welds_err}",
                    Self::table_name()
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
                        Self::table_name()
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
        + AfterUpdate
        + BeforeCreate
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
    fn find_self(
        primary_key: <Tbl as PrimaryKeyValue>::PrimaryKeyType,
    ) -> QueryBuilder<Tbl>;

    async fn get(
        primary_key: <Tbl as PrimaryKeyValue>::PrimaryKeyType,
    ) -> Result<Option<DbState<Tbl>>, WeldsError> {
        Self::find_self(primary_key)
            .fetch_one_optional(&get_read_db_conn().await)
            .await
    }

    async fn insert(new_item: impl Into<Tbl>) -> Result<(), WeldsError> {
        let new_item = new_item.into();

        DbState::new_uncreated(new_item.clone())
            .save(&get_primary_db_conn().await)
            .await?;

        if let Some(rep_conn) = get_replica_db_conn().await {
            return DbState::new_uncreated(new_item).save(&rep_conn).await;
        }

        Ok(())
    }

    async fn update(new_item: impl Into<Tbl>) -> Result<(), WeldsError> {
        let new_item = new_item.into();

        DbState::db_loaded(new_item.clone())
            .save(&get_primary_db_conn().await)
            .await?;

        if let Some(rep_conn) = get_replica_db_conn().await {
            DbState::db_loaded(new_item).save(&rep_conn).await?;
        }

        Ok(())
    }

    async fn upsert(new_item: impl Into<Tbl>) -> Result<bool, WeldsError> {
        let new_item = new_item.into();

        if let Some(existing_item) = Self::get(new_item.primary_key_value()).await? {
            if new_item == existing_item.into_inner() {
                return Ok(false);
            } else {
                Self::update(new_item).await?;
                return Ok(false);
            }
        }

        Self::insert(new_item).await?;
        Ok(true)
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
