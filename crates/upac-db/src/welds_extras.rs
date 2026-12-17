#![allow(async_fn_in_trait)]

use std::fmt::Debug;
use tokio::sync::OnceCell;
use welds::{
    Row, WeldsError,
    check::Issue,
    connections::any::AnyClient,
    migrations::{MigrationStep, TableState},
    model_traits::{
        ColumnDefaultCheck, HasSchema, TableColumns, TableInfo, UpdateFromRow,
        WriteToArgs,
        hooks::{AfterCreate, AfterUpdate, BeforeCreate, BeforeUpdate},
    },
    query::{builder::QueryBuilder, clause::ClauseColVal},
    state::DbState,
};

static PRIMARY_DB: OnceCell<AnyClient> = OnceCell::const_new();

pub async fn get_primary_db_conn() -> AnyClient {
    PRIMARY_DB
        .get_or_init(|| async {
            let primary_db_url_key = "PRIMARY_DATABASE_URL";
            let primary_db_url =
                std::env::var(primary_db_url_key).unwrap_or_else(|err| {
                    panic!(
                        "ERROR: missing {primary_db_url_key} environment variable!\n{err}"
                    )
                });
            welds::connections::connect(primary_db_url.clone())
                .await
                .unwrap_or_else(|db_err| panic!("ERROR: must be able to connect to {primary_db_url_key}: {primary_db_url}\n{db_err}"))
        })
        .await
        .clone()
}

static REPLICA_DB: OnceCell<Option<AnyClient>> = OnceCell::const_new();

pub async fn get_replica_db_conn() -> Option<AnyClient> {
    REPLICA_DB
        .get_or_init(|| async {
            let replica_db_url_key = "REPLICA_DATABASE_URL";
            if let Ok(replica_db_url) = std::env::var(replica_db_url_key) {
                return Some(welds::connections::connect(replica_db_url.clone())
                    .await
                    .unwrap_or_else(|db_err| panic!("ERROR: must be able to connect to {replica_db_url_key}: {replica_db_url}\n{db_err}")));
            }
            None
        })
        .await
        .clone()
}

pub async fn get_read_db_conn() -> AnyClient {
    if let Some(replica_conn) = get_replica_db_conn().await {
        return replica_conn;
    }
    get_primary_db_conn().await
}

pub trait MigraTable<Tbl, PK>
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

    fn migration_create(_state: &TableState) -> Result<(), MigrationStep>;

    async fn migration_issues() -> Result<Vec<Issue>, WeldsError> {
        let primary_issues =
            welds::check::schema::<Tbl>(&get_primary_db_conn().await).await?;
        if !primary_issues.is_empty() {
            return Ok(primary_issues);
        }
        if let Some(replica_conn) = get_replica_db_conn().await {
            return welds::check::schema::<Tbl>(&replica_conn).await;
        }
        Ok(Vec::new())
    }

    fn find_self(primary_key: PK) -> QueryBuilder<Tbl>;

    async fn get(primary_key: PK) -> Result<Option<DbState<Tbl>>, WeldsError> {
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

    async fn upsert(
        primary_key: PK,
        new_item: impl Into<Tbl>,
    ) -> Result<bool, WeldsError> {
        let new_item = new_item.into();

        if let Some(existing_item) = Self::get(primary_key).await?
            && new_item == existing_item.into_inner()
        {
            return Ok(false);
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
            Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, sqlx::Type,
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
