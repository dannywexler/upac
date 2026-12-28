#![allow(async_fn_in_trait)]

use std::{
    collections::HashMap,
    fmt::{Debug, Display},
    hash::Hash,
};
use welds::{
    Row, TransactStart, WeldsError,
    check::Issue,
    connections::any::AnyClient,
    migrations::{MigrationStep, TableState},
    model_traits::{
        ColumnDefaultCheck, HasSchema, PrimaryKeyValue, TableColumns, TableInfo,
        UniqueIdentifier, UpdateFromRow, WriteToArgs,
        hooks::{
            AfterCreate, AfterDelete, AfterUpdate, BeforeCreate, BeforeDelete,
            BeforeUpdate,
        },
    },
    query::{builder::QueryBuilder, clause::ClauseColVal, insert::bulk_insert_with_ids},
    state::DbState,
};

use crate::{
    BulkUpsertOutcome, DB_NEWTYPE_COLUMNS, DbOp, UpsertOutcome,
    db_connections::{get_primary_db_conn, get_read_db_conn, get_replica_db_conn},
    start_db_span,
};

const BULK_CHUNK_SIZE: usize = 20_000;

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
        + Unpin
        + Clone
        + ColumnDefaultCheck
        + Debug
        + PartialEq
        + PrimaryKeyValue
        + Send
        + TryFrom<Row>
        + UpdateFromRow
        + WriteToArgs,
    <Tbl as HasSchema>::Schema: TableInfo + TableColumns + UniqueIdentifier,
    <Tbl as PrimaryKeyValue>::PrimaryKeyType: Clone + Display + Ord + Eq + Hash,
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

    fn find_primary_keys(
        primary_keys: &[<Tbl as PrimaryKeyValue>::PrimaryKeyType],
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

    async fn zz_bulk_upsert(
        existing_items: Vec<Tbl>,
        new_items: Vec<Tbl>,
    ) -> Result<BulkUpsertOutcome, WeldsError> {
        let span = start_db_span(
            DbOp::BulkUpsert,
            Self::table_name(),
            "{db.bulk_upsert.total} TOTAL: {db.bulk_upsert.inserted} INS, {db.bulk_upsert.updated} UPD, {db.bulk_upsert.deleted} DEL, {db.bulk_upsert.equal} EQ",
        );

        let new_items_count = new_items.len();
        span.db_attr("bulk_upsert.total", new_items_count);

        let mut to_insert = vec![];
        let mut to_update = vec![];

        let mut existing_items_map = HashMap::with_capacity(existing_items.len());
        for existing_item in existing_items.into_iter() {
            existing_items_map.insert(existing_item.primary_key_value(), existing_item);
        }

        for new_item in new_items {
            if let Some(found_item) =
                existing_items_map.remove(&new_item.primary_key_value())
            {
                if found_item != new_item {
                    to_update.push(new_item);
                }
            } else {
                to_insert.push(new_item);
            }
        }

        let primary_client = get_primary_db_conn().await;
        let maybe_replica_client = get_replica_db_conn().await;

        if !to_insert.is_empty() {
            Self::zz_bulk_insert(&to_insert, &primary_client).await?;
            if let Some(replica_client) = maybe_replica_client.clone() {
                Self::zz_bulk_insert(&to_insert, &replica_client).await?;
            }
        }

        if !to_update.is_empty() {
            Self::zz_bulk_update(&to_update, &primary_client).await?;
            if let Some(replica_client) = maybe_replica_client.clone() {
                Self::zz_bulk_update(&to_update, &replica_client).await?;
            }
        }

        if !existing_items_map.is_empty() {
            let pks_to_delete: Vec<_> = existing_items_map.keys().cloned().collect();
            Self::zz_bulk_delete(&pks_to_delete, &primary_client).await?;
            if let Some(replica_client) = maybe_replica_client.clone() {
                Self::zz_bulk_delete(&pks_to_delete, &replica_client).await?;
            }
        }

        let total = new_items_count;
        let inserted = to_insert.len();
        let updated = to_update.len();
        let deleted = existing_items_map.len();
        let equal = total - inserted - updated - deleted;

        span.db_attr("bulk_upsert.inserted", inserted);
        span.db_attr("bulk_upsert.updated", updated);
        span.db_attr("bulk_upsert.deleted", deleted);
        span.db_attr("bulk_upsert.equal", equal);

        Ok(BulkUpsertOutcome {
            total,
            inserted,
            updated,
            deleted,
            equal,
        })
    }

    async fn zz_bulk_insert(
        insert_items: &[Tbl],
        client: &AnyClient,
    ) -> Result<(), WeldsError> {
        let total_chunks = insert_items.len() / BULK_CHUNK_SIZE + 1;
        for (idx, items_chunk) in insert_items.chunks(BULK_CHUNK_SIZE).enumerate() {
            let span = start_db_span(
                DbOp::Insert,
                Self::table_name(),
                "chunk {db.bulk_insert.chunk_num}/{db.bulk_insert.total_chunks} with {db.bulk_insert.chunk_rows} rows",
            );
            span.db_attr("bulk_insert.chunk_num", idx + 1);
            span.db_attr("bulk_insert.chunk_rows", items_chunk.len());
            span.db_attr("bulk_insert.total_chunks", total_chunks);
            bulk_insert_with_ids(client, items_chunk).await?;
        }
        Ok(())
    }

    async fn zz_bulk_update(
        update_items: &[Tbl],
        client: &AnyClient,
    ) -> Result<(), WeldsError> {
        let total_chunks = update_items.len() / BULK_CHUNK_SIZE + 1;
        for (idx, items_chunk) in update_items.chunks(BULK_CHUNK_SIZE).enumerate() {
            let span = start_db_span(
                DbOp::BulkUpdate,
                Self::table_name(),
                "chunk {db.bulk_update.chunk_num}/{db.bulk_update.total_chunks} with {db.bulk_update.chunk_rows} rows",
            );
            span.db_attr("bulk_update.chunk_num", idx + 1);
            span.db_attr("bulk_update.chunk_rows", items_chunk.len());
            span.db_attr("bulk_update.total_chunks", total_chunks);
            let chunk_pks: Vec<_> = items_chunk
                .iter()
                .map(|it| it.primary_key_value())
                .collect();
            let txn = client.begin().await.map_err(WeldsError::Database)?;
            Self::find_primary_keys(&chunk_pks).delete(&txn).await?;
            bulk_insert_with_ids(&txn, items_chunk).await?;
            txn.commit().await?;
        }
        Ok(())
    }

    async fn zz_bulk_delete(
        primary_keys: &[<Tbl as PrimaryKeyValue>::PrimaryKeyType],
        client: &AnyClient,
    ) -> Result<(), WeldsError> {
        let total_chunks = primary_keys.len() / BULK_CHUNK_SIZE + 1;
        for (idx, items_chunk) in primary_keys.chunks(BULK_CHUNK_SIZE).enumerate() {
            let span = start_db_span(
                DbOp::BulkDelete,
                Self::table_name(),
                "chunk {db.bulk_delete.chunk_num}/{db.bulk_delete.total_chunks} with {db.bulk_delete.chunk_rows} rows",
            );
            span.db_attr("bulk_delete.chunk_num", idx + 1);
            span.db_attr("bulk_delete.chunk_rows", items_chunk.len());
            span.db_attr("bulk_delete.total_chunks", total_chunks);
            Self::find_primary_keys(items_chunk).delete(client).await?;
        }
        Ok(())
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
