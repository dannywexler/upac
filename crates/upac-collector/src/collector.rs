use std::{fmt::Display, sync::LazyLock, time::Instant};

use fluent_io::{command::OuchBinary, folder::Folder};
use tokio::task::JoinSet;
use upac_db::{db_connections::get_read_db_conn, db_sync, table::git_tbl::GitRepoId};
use upac_fetching::fetch_manager::FetchManager;
use upac_tracing::{SimpleConsoleSpanReporter, humanize_nanos};

use crate::{collect_cargo::CargoCollector, collect_git_repos::GithubUser};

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

pub trait Collector {
    fn name(&self) -> &'static str;

    fn collect(&self) -> impl Future<Output = CollectResult<()>>;
}

fn all_collectors() -> Vec<impl Collector> {
    vec![CargoCollector]
}

pub async fn collect_all() {
    println!("Data folder: {}", *DATA_FOLDER);
    let _ = dotenvy::dotenv();
    get_read_db_conn().await;
    fastrace::set_reporter(
        SimpleConsoleSpanReporter::for_collector(),
        fastrace::collector::Config::default(),
    );
    db_sync().await;
    for collector in all_collectors() {
        let start = Instant::now();
        println!("Started collecting {}", collector.name());
        collector
            .collect()
            .await
            .map(|_| {
                println!(
                    "Successfully collected {} in {}",
                    collector.name(),
                    humanize_nanos(start.elapsed().as_nanos() as u64)
                );
            })
            .unwrap_or_else(|err_msg| {
                println!("ERROR collecting {}", collector.name());
                println!("{}", err_msg);
            });
        fastrace::flush();
    }

    let grid: GithubUser = "https://github.com/fast/fastrace"
        .parse::<GitRepoId>()
        .expect("Valid GitRepoId")
        .try_into()
        .expect("Valid GithubUser");

    let mut tasks = JoinSet::new();

    let manager_name = "Github user repos";
    println!("Spawning {manager_name} fetcher");
    let gitub_user_fetcher = FetchManager::<GithubUser>::spawn(manager_name, &mut tasks);
    println!("Spawned {manager_name} fetcher");
    println!("Adding user {grid}");
    gitub_user_fetcher.add_item(grid.clone());
    println!("Added user {grid}");

    tasks.join_all().await;
    println!("All tasks finished");

    fastrace::flush();
}
