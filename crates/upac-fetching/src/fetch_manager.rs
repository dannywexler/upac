use std::{
    cmp::Reverse,
    fmt::Display,
    hash::Hash,
    sync::{Arc, Mutex},
};

use fastrace::{Span, collector::SpanContext, future::FutureExt};
use jiff::Timestamp;
use priority_queue::PriorityQueue;
use tokio::{sync::Notify, task::JoinSet};
use upac_tracing::{AppService, SERVICE_NAME_KEY, start_child_span};

pub trait FetchableItem: Hash + Eq + Clone + Display + Send + Sync + 'static {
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
        loop {
            while let Some(item) = self.peek_next_todo_item() {
                let root_span = Span::root("start {name} loop", SpanContext::random())
                    .with_properties(|| {
                        [
                            (SERVICE_NAME_KEY, AppService::FetchManager.to_string()),
                            ("FetchManager.name", self.name.clone()),
                        ]
                    });
                self.fetch_next_todo(item).in_span(root_span).await;
            }
            // TODO process younglings queue

            self.todos.notify.notified().await;
        }
    }

    async fn fetch_next_todo(&mut self, item: I) {
        let span = start_child_span(
            AppService::FetchManager,
            "{name} todo item {todo_item}. {total_todos} todos remaining",
        );
        let output = item.fetch_item().await;
        span.add_attr("name", self.name.clone());
        span.add_attr("todo_item", item.to_string());
        {
            let mut todoq = self.todos.todo_queue.lock().unwrap();
            todoq.remove(&item);
            span.add_attr("total_todos", todoq.len());
        }

        match output {
            Ok(updated_on) => {
                self.younglings.push(item, Reverse(updated_on));
            }
            Err(err_msg) => {
                span.record_exception(err_msg);
            }
        };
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
