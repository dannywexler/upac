use std::{
    cmp::Reverse,
    fmt::Display,
    hash::Hash,
    sync::{Arc, Mutex},
    time::Duration,
};

use csv::Writer;
use fastrace::{Span, collector::SpanContext, future::FutureExt};
use fluent_io::folder::FolderActions;
use jiff::Timestamp;
use priority_queue::PriorityQueue;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tokio::{sync::Notify, task::JoinSet};
use upac_env::COLLECT_ENV;
use upac_tracing::{AppService, SERVICE_NAME_KEY, SKIP_THIS_SPAN, start_child_span};

pub trait FetchableItem:
    Hash + Eq + Clone + Display + Serialize + DeserializeOwned + Send + Sync + 'static
{
    fn fetch_item(&self) -> impl Future<Output = Result<Timestamp, String>> + Send;
}

struct FetchManagerTodos<I: FetchableItem> {
    todo_queue: Mutex<PriorityQueue<I, Reverse<Timestamp>>>,
    notify: Notify,
}

#[derive(Clone)]
pub struct FetchManagerHandle<I: FetchableItem> {
    todos: Arc<FetchManagerTodos<I>>,
}

impl<I: FetchableItem> FetchManagerHandle<I> {
    pub fn add_item(&self, item: I) {
        let mut queue = self.todos.todo_queue.lock().unwrap();
        if queue.get(&item).is_none() {
            queue.push(item, Reverse(Timestamp::now()));
            self.todos.notify.notify_one();
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct TodosRow<I: FetchableItem> {
    item: I,
    date_added: Timestamp,
}

#[derive(Debug, Serialize, Deserialize)]
struct YounglingFetchedRow<I: FetchableItem> {
    item: I,
    date_fetched: Timestamp,
}

#[derive(Debug, Serialize, Deserialize)]
struct YounglingUpdatedRow<I: FetchableItem> {
    item: I,
    date_updated: Timestamp,
}

#[derive(Debug, Serialize, Deserialize)]
struct RecentlyUpdateRow<I: FetchableItem> {
    item: I,
    date_updated: Timestamp,
}

#[derive(Debug, Serialize, Deserialize)]
struct OldestFetchedRow<I: FetchableItem> {
    item: I,
    date_fetched: Timestamp,
}

pub struct FetchManager<I: FetchableItem> {
    name: String,
    todos: Arc<FetchManagerTodos<I>>,
    younglings_fetched: PriorityQueue<I, Reverse<Timestamp>>,
    younglings_updated: PriorityQueue<I, Reverse<Timestamp>>,
    recently_updated: PriorityQueue<I, Reverse<Timestamp>>,
    oldest_fetched: PriorityQueue<I, Timestamp>,
}

impl<I: FetchableItem> FetchManager<I> {
    pub fn spawn(
        name: impl AsRef<str>,
        tasks: &mut JoinSet<()>,
    ) -> FetchManagerHandle<I> {
        let todos = Arc::new(FetchManagerTodos {
            todo_queue: Mutex::new(PriorityQueue::new()),
            notify: Notify::default(),
        });
        let manager = Self {
            name: name.as_ref().replace(" ", "_").to_string(),
            todos: Arc::clone(&todos),
            younglings_fetched: PriorityQueue::new(),
            younglings_updated: PriorityQueue::new(),
            recently_updated: PriorityQueue::new(),
            oldest_fetched: PriorityQueue::new(),
        };
        tasks.spawn(manager.start_running());
        FetchManagerHandle { todos }
    }

    async fn start_running(mut self) {
        println!("Fetch manager {} sleeping before starting", self.name);
        tokio::time::sleep(Duration::from_mins(1)).await;
        println!("Fetch manager {} actually starting", self.name);
        loop {
            let mut remaining_todos = 0;
            {
                let root_span = Span::root(
                    "ran {manager_name} loop. {todos} TODO",
                    SpanContext::random(),
                );
                let svc = AppService::FetchManager.to_string();
                let name_prop = format!("{}.manager_name", svc);
                root_span.add_property(|| (SERVICE_NAME_KEY, svc.clone()));
                root_span.add_property(|| (name_prop, self.name.clone()));

                let ignore_span = Span::enter_with_parent(SKIP_THIS_SPAN, &root_span);
                remaining_todos = self.run_one_loop().in_span(ignore_span).await;

                let todos_prop = format!("{}.todos", svc);
                root_span.add_property(|| (todos_prop, remaining_todos.to_string()));
            }
            if remaining_todos == 0 {
                tokio::time::sleep(Duration::from_hours(1)).await;
            }
        }
    }

    async fn run_one_loop(&mut self) -> usize {
        let mut remaining_todos = 0;
        let mut completed_todos = 0;
        for _ in 0..10 {
            if let Some(item) = self.peek_next_todo_item() {
                // self.fetch_next_todo(item).in_span(root_span).await;
                remaining_todos = self.fetch_next_todo(item).await;
                completed_todos += 1;
            }
        }

        // Promote any younglings that are ready
        while let Some(oldest_youngling) = self.younglings_fetched.peek()
            && oldest_youngling.1.0
                < Timestamp::now() - Duration::from_hours(COLLECT_ENV.CACHE_HOURS)
        {
            let found_youngling_fetched =
                self.younglings_fetched.pop().expect("must have");

            let found_youngling_updated = self
                .younglings_updated
                .remove(&found_youngling_fetched.0)
                .expect("must have");

            self.recently_updated
                .push(found_youngling_updated.0, found_youngling_updated.1);

            self.oldest_fetched
                .push(found_youngling_fetched.0, found_youngling_fetched.1.0);
        }

        let mut completed_recent_updates = 0;
        for _ in 0..10 {
            if let Some(recent_update) = self.recently_updated.peek() {
                println!("found_{}_updated: {}", recent_update.0, recent_update.1.0);
                completed_recent_updates += 1;
            }
        }

        let mut completed_oldest_fetched = 0;
        for _ in 0..5 {
            if let Some(old_fetched) = self.oldest_fetched.peek() {
                println!("found_{}_fetched: {}", old_fetched.0, old_fetched.1);
                completed_oldest_fetched += 1;
            }
        }

        self.persist_to_disk();

        if completed_todos == 0
            && completed_recent_updates == 0
            && completed_oldest_fetched == 0
        {
            // If nothing to do, wait till something to do (prevent any infinite loops)
            self.todos.notify.notified().await;
        }
        remaining_todos
    }

    async fn fetch_next_todo(&mut self, item: I) -> usize {
        let span = start_child_span(
            AppService::FetchManager,
            "{manager_name} todo item {todo_item}",
        );
        let output = item.fetch_item().await;
        span.add_attr("manager_name", self.name.clone());
        span.add_attr("todo_item", item.to_string());
        let mut todoq = self.todos.todo_queue.lock().unwrap();
        todoq.remove(&item);
        let remaining = todoq.len();

        match output {
            Ok(updated_on) => {
                self.younglings_fetched
                    .push(item.clone(), Reverse(Timestamp::now()));
                self.younglings_updated.push(item, Reverse(updated_on));
            }
            Err(err_msg) => {
                span.record_exception(err_msg);
            }
        };
        remaining
    }

    fn peek_next_todo_item(&self) -> Option<I> {
        self.todos
            .todo_queue
            .lock()
            .unwrap()
            .peek()
            .map(|(item, _)| item.clone())
    }

    fn persist_to_disk(&self) {
        let span = start_child_span(
            AppService::FetchManager,
            "persist {manager_name} queues to disk",
        );
        span.add_attr("manager_name", self.name.clone());

        let mut combined_error = String::new();

        {
            let todo_items = self
                .todos
                .todo_queue
                .lock()
                .unwrap()
                .clone()
                .into_sorted_iter()
                .map(|(item, date)| TodosRow {
                    item,
                    date_added: date.0,
                });
            if let Err(msg) = write_csv(&self.name, "todos", todo_items) {
                combined_error.push_str(&msg);
            }
        }

        let younglings_fetched_items = self
            .younglings_fetched
            .clone()
            .into_sorted_iter()
            .map(|(item, date)| YounglingFetchedRow {
                item,
                date_fetched: date.0,
            });
        if let Err(msg) =
            write_csv(&self.name, "younglings_fetched", younglings_fetched_items)
        {
            combined_error.push_str(&msg);
        }

        let younglings_updated_items = self
            .younglings_updated
            .clone()
            .into_sorted_iter()
            .map(|(item, date)| YounglingUpdatedRow {
                item,
                date_updated: date.0,
            });
        if let Err(msg) =
            write_csv(&self.name, "younglings_updated", younglings_updated_items)
        {
            combined_error.push_str(&msg);
        }

        let recently_updated_items = self
            .recently_updated
            .clone()
            .into_sorted_iter()
            .map(|(item, date)| RecentlyUpdateRow {
                item,
                date_updated: date.0,
            });
        if let Err(msg) =
            write_csv(&self.name, "recently_updated", recently_updated_items)
        {
            combined_error.push_str(&msg);
        }

        let oldest_fetched_items =
            self.oldest_fetched
                .clone()
                .into_sorted_iter()
                .map(|(item, date)| OldestFetchedRow {
                    item,
                    date_fetched: date,
                });
        if let Err(msg) = write_csv(&self.name, "oldest_fetched", oldest_fetched_items) {
            combined_error.push_str(&msg);
        }

        if !combined_error.is_empty() {
            span.record_exception(combined_error);
        }
    }
}

fn write_csv<T: Serialize>(
    mananger_name: &str,
    file_name: &str,
    items: impl Iterator<Item = T>,
) -> Result<(), String> {
    let parent_folder = COLLECT_ENV
        .DATA_FOLDER
        .clone()
        .folder("fetch_managers")
        .folder(mananger_name);
    parent_folder.ensure_exists();
    let dest_path = format!("{parent_folder}/{file_name}.csv");
    let mut wtr = Writer::from_path(dest_path).map_err(|err| {
        format!("Tried to open writer for {file_name}.csv\nGot error: {err:#?}")
    })?;

    for (idx, item) in items.enumerate() {
        wtr.serialize(item).map_err(|err| format!("Tried to serialize item index {idx} to {file_name}.csv\nGot error: {err:#?}"))?;
    }
    wtr.flush()
        .map_err(|err| format!("Tried to flush {file_name}.csv\nGot error: {err:#?}"))?;
    Ok(())
}
