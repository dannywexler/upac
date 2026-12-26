use std::{
    cmp::Reverse,
    fmt::Display,
    hash::Hash,
    sync::{Arc, Mutex},
    time::Duration,
};

use jiff::Timestamp;
use priority_queue::PriorityQueue;
use tokio::{sync::Notify, task::JoinSet};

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
}

impl<I: FetchableItem> FetchManager<I> {
    pub fn spawn(tasks: &mut JoinSet<()>) -> FetchManagerHandle<I> {
        let todos = Arc::new(FetchManagerTodos {
            todo_queue: Mutex::new(PriorityQueue::new()),
            notify: Notify::default(),
        });
        let manager = Self {
            todos: Arc::clone(&todos),
            younglings: PriorityQueue::new(),
        };
        tasks.spawn(manager.run());
        FetchManagerHandle { todos }
    }

    async fn run(mut self) {
        loop {
            while let Some(item) = self.peek_next_todo_item() {
                println!("Processing item: {item}");
                tokio::time::sleep(Duration::from_secs(5)).await;
                let output = item.fetch_item().await;
                self.todos.todo_queue.lock().unwrap().remove(&item);
                if let Some(new_item_timestamp) = output {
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
