//! Running work that the user can stop.
use crate::{Error, Result, lock};
use obx_sql::Canceller;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Jobs(Mutex<HashMap<String, Arc<Work>>>);

#[derive(Default)]
struct Work {
    stopped: AtomicBool,
    queries: Mutex<Vec<Canceller>>,
}

/// Registered as long as it lives.
pub struct Job<'a> {
    jobs: &'a Jobs,
    id: String,
    work: Arc<Work>,
}

impl Jobs {
    pub fn start(&self, id: &str) -> Job<'_> {
        let work = Arc::new(Work::default());
        lock(&self.0).insert(id.to_owned(), work.clone());
        Job { jobs: self, id: id.to_owned(), work }
    }

    pub fn cancel(&self, id: &str) {
        let work = lock(&self.0).get(id).cloned();
        if let Some(work) = work {
            work.stopped.store(true, Relaxed);
            lock(&work.queries).iter().for_each(Canceller::cancel);
        }
    }
}

impl Job<'_> {
    /// Also interrupts this query when the job is cancelled.
    pub fn watch(&self, canceller: Canceller) {
        lock(&self.work.queries).push(canceller);
    }

    pub fn stopped(&self) -> bool {
        self.work.stopped.load(Relaxed)
    }

    pub fn check(&self) -> Result<()> {
        if self.stopped() { Err(Error::cancelled()) } else { Ok(()) }
    }

    /// Replaces the error that an interrupted query reports.
    pub fn explain<T>(&self, result: Result<T>) -> Result<T> {
        if result.is_err() {
            self.check()?
        }
        result
    }
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        let mut jobs = lock(&self.jobs.0);
        if jobs.get(&self.id).is_some_and(|work| Arc::ptr_eq(work, &self.work)) {
            jobs.remove(&self.id);
        }
    }
}
