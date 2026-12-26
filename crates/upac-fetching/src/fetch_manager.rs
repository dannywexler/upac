use std::{
    cmp::Reverse,
    fmt::Display,
    hash::Hash,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use jiff::Timestamp;
use priority_queue::PriorityQueue;
use tokio::{sync::Notify, task::JoinSet};
use upac_tracing::humanize_nanos;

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
        tasks.spawn(manager.run());
        FetchManagerHandle { todos }
    }

    async fn run(mut self) {
        tokio::time::sleep(Duration::from_mins(3)).await;
        println!("FetchManager -> {} -> starting to run", self.name);

        loop {
            while let Some(item) = self.peek_next_todo_item() {
                let start = Instant::now();
                let output = item.fetch_item().await;
                let mut todoq = self.todos.todo_queue.lock().unwrap();
                todoq.remove(&item);

                if let Some(new_item_timestamp) = output {
                    let remaining_items = todoq.len();
                    if remaining_items % 100 == 0 {
                        println!(
                            "FetchManager -> {} -> processed item: {} in {}",
                            self.name,
                            item,
                            humanize_nanos(start.elapsed().as_nanos() as u64)
                        );
                        println!(
                            "FetchManager -> {} -> there are now {} remaining items in todo queue",
                            self.name, remaining_items,
                        );
                    }
                    self.younglings.push(item, Reverse(new_item_timestamp));
                }
            }

            // TODO process younglings queue

            self.todos.notify.notified().await;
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
