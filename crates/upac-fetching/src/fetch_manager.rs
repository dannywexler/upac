use std::{
    cmp::Reverse,
    fmt::Display,
    hash::Hash,
    sync::{Arc, Mutex},
    time::Instant,
};

use fastrace::{Span, collector::SpanContext, future::FutureExt};
use jiff::Timestamp;
use priority_queue::PriorityQueue;
use tokio::{sync::Notify, task::JoinSet};
use upac_tracing::{AppService, SERVICE_NAME_KEY, start_child_span};

pub trait FetchableItem: Hash + Eq + Clone + Display + Send + Sync + 'static {
    fn fetch_item(&self) -> impl Future<Output = Option<Timestamp>> + Send;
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

pub struct FetchManager<I: FetchableItem> {
    todos: Arc<FetchManagerTodos<I>>,
    younglings: PriorityQueue<I, Reverse<Timestamp>>,
    name: String,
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
            todos: Arc::clone(&todos),
            younglings: PriorityQueue::new(),
            name: name.as_ref().to_string(),
        };
        tasks.spawn(manager.start_running());
        FetchManagerHandle { todos }
    }

    async fn start_running(mut self) {
        println!("FetchManager -> {} -> starting to run", self.name);

        loop {
            println!("FetchManager -> {} -> top of loop", self.name);
            let root_span = Span::root("start {name} loop", SpanContext::random())
                .with_properties(|| {
                    [
                        (SERVICE_NAME_KEY, AppService::FetchManager.to_string()),
                        ("FetchManager.name", self.name.clone()),
                    ]
                });
            self.run_one_loop().in_span(root_span).await;
            // TODO process younglings queue

            println!("FetchManager -> {} -> bottom of loop", self.name);
            self.todos.notify.notified().await;
        }
    }

    async fn run_one_loop(&mut self) {
        if let Some(item) = self.peek_next_todo_item() {
            self.fetch_next_todo(item).await
        }
    }

    async fn fetch_next_todo(&mut self, item: I) {
        let span = start_child_span(
            AppService::FetchManager,
            "{name} todo item {todo_item}. {total_todos} todos remaining",
        );
        span.add_attr("name", self.name.clone());
        span.add_attr("todo_item", item.to_string());
        let start = Instant::now();
        let output = item.fetch_item().await;
        let mut todoq = self.todos.todo_queue.lock().unwrap();
        todoq.remove(&item);

        if let Some(new_item_timestamp) = output {
            let remaining_items = todoq.len();
            span.add_attr("total_todos", remaining_items);
            println!(
                "FetchManager -> {} -> processed item: {} in {:?}",
                self.name,
                item,
                start.elapsed()
            );
            println!(
                "FetchManager -> {} -> there are now {} remaining items in todo queue",
                self.name, remaining_items,
            );
            self.younglings.push(item, Reverse(new_item_timestamp));
        }
    }

    fn peek_next_todo_item(&self) -> Option<I> {
        self.todos
            .todo_queue
            .lock()
            .unwrap()
            .peek()
            .map(|(item, _)| item.clone())
    }
}
