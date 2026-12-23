use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous,
};
use tokio::sync::OnceCell;
use welds::connections::any::AnyClient;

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
            resolve_sqlite_or_pg_connection(&primary_db_url, true).await
        })
        .await
        .clone()
}

static REPLICA_DB: OnceCell<Option<AnyClient>> = OnceCell::const_new();

pub async fn get_replica_db_conn() -> Option<AnyClient> {
    REPLICA_DB
        .get_or_init(|| async {
            if let Ok(replica_db_url) = std::env::var("REPLICA_DATABASE_URL") {
                return Some(
                    resolve_sqlite_or_pg_connection(&replica_db_url, false).await,
                );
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

async fn resolve_sqlite_or_pg_connection(db_url: &str, is_primary: bool) -> AnyClient {
    let label = if is_primary { "primary" } else { "replica" };
    if let Some(db_path) = db_url.strip_prefix("sqlite://") {
        let options = SqliteConnectOptions::new()
            .filename(db_path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal);
        let pool = SqlitePoolOptions::new()
            .connect_with(options)
            .await
            .unwrap_or_else(|db_err| {
                panic!(
                    "ERROR: must be able to connect to {label} sqlite db at {db_path}\n{db_err}"
                )
            });
        AnyClient::Sqlite(pool.into())
    } else {
        return welds::connections::connect(db_url)
            .await
            .unwrap_or_else(|db_err| {
                panic!("ERROR: must be able to connect to {label} postgres db\n{db_err}")
            });
    }
}
