use std::{fmt::Display, sync::LazyLock, time::Duration};

use fluent_io::{command::OuchBinary, folder::Folder};
use tokio::task::JoinSet;
use upac_db::{db_connections::get_read_db_conn, db_sync, table::git_tbl::GitRepoId};
use upac_fetching::fetch_manager::FetchManager;
use upac_tracing::init_collector_tracing;

use crate::{collect_cargo::collect_cargo_crates, collect_git_repos::GithubUser};

pub static OUCH: LazyLock<OuchBinary> =
    LazyLock::new(|| OuchBinary::find().expect("Must have ouch binary"));

pub static DATA_FOLDER: LazyLock<Folder> =
    LazyLock::new(|| Folder::new(std::env::var("DATA_FOLDER").unwrap_or("data".into())));

pub type CollectResult<T = ()> = Result<T, String>;

pub trait CollectableResult<T> {
    fn tried_to<F, M>(self, action: F) -> Result<T, String>
    where
        M: AsRef<str>,
        F: FnOnce() -> M;
}

impl<T, E: Display> CollectableResult<T> for Result<T, E> {
    fn tried_to<F, M>(self, action: F) -> Result<T, String>
    where
        M: AsRef<str>,
        F: FnOnce() -> M,
    {
        self.map_err(|e| {
            let msg = action();
            let msg = msg.as_ref();
            format!("Tried to: {msg}\nGot error: {e}")
        })
    }
}

pub async fn collect_all() {
    println!("Data folder: {}", *DATA_FOLDER);
    init_collector_tracing();
    get_read_db_conn().await;
    db_sync().await;

    let fastrace_user: GithubUser = "https://github.com/fast/fastrace"
        .parse::<GitRepoId>()
        .expect("Valid GitRepoId")
        .try_into()
        .expect("Valid GithubUser");

    let dtolnay_user: GithubUser = "https://github.com/dtolnay/thiserror"
        .parse::<GitRepoId>()
        .expect("Valid GitRepoId")
        .try_into()
        .expect("Valid GithubUser");

    let serde_user: GithubUser = "https://github.com/serde-rs/serde"
        .parse::<GitRepoId>()
        .expect("Valid GitRepoId")
        .try_into()
        .expect("Valid GithubUser");

    let mut tasks = JoinSet::new();

    let manager_name = "Github user repos";
    let gitub_user_fetcher = FetchManager::<GithubUser>::spawn(manager_name, &mut tasks);
    gitub_user_fetcher.add_item(fastrace_user);
    gitub_user_fetcher.add_item(dtolnay_user);
    gitub_user_fetcher.add_item(serde_user);

    loop {
        collect_cargo_crates(&gitub_user_fetcher).await;
        fastrace::flush();
        tokio::time::sleep(Duration::from_hours(24)).await;
        if false {
            break;
        }
    }

    tasks.join_all().await;
    println!("All tasks finished");

    fastrace::flush();
}
