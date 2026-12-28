use std::{
    collections::HashMap,
    sync::{
        Arc, LazyLock, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{Mutex as AsyncMutex, Notify, OwnedMutexGuard};

pub(super) const CANCELLED: &str = "Загрузка отменена";
type Writers = HashMap<String, Weak<AsyncMutex<()>>>;
static WRITERS: LazyLock<Mutex<Writers>> = LazyLock::new(Mutex::default);
static ACTIVE: LazyLock<Mutex<HashMap<u32, Arc<Stop>>>> = LazyLock::new(Mutex::default);

pub(super) async fn writer(page: &str) -> OwnedMutexGuard<()> {
    let lock = {
        let mut writers = WRITERS.lock().unwrap();
        writers.retain(|_, lock| lock.strong_count() > 0);
        let entry = writers.entry(page.into()).or_default();
        entry.upgrade().unwrap_or_else(|| {
            let lock = Arc::new(AsyncMutex::new(()));
            *entry = Arc::downgrade(&lock);
            lock
        })
    };
    lock.lock_owned().await
}

#[derive(Default)]
pub(crate) struct Stop {
    stopped: AtomicBool,
    changed: Notify,
}

impl Stop {
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.stopped.load(Ordering::Acquire) {
            Err(CANCELLED.into())
        } else {
            Ok(())
        }
    }

    pub(crate) async fn wait<F: Future>(&self, future: F) -> Result<F::Output, String> {
        self.check()?;
        tokio::select! {
            biased;
            _ = self.changed.notified() => Err(CANCELLED.into()),
            result = future => Ok(result),
        }
    }
}

pub(super) struct Operation {
    id: Option<u32>,
    pub stop: Arc<Stop>,
}

impl Operation {
    pub fn start(id: Option<u32>) -> Result<Self, String> {
        let stop = Arc::new(Stop::default());
        if let Some(id) = id {
            let mut active = ACTIVE.lock().unwrap();
            if active.contains_key(&id) {
                return Err("Повторный номер загрузки".into());
            }
            active.insert(id, stop.clone());
        }
        Ok(Self { id, stop })
    }
}

impl Drop for Operation {
    fn drop(&mut self) {
        if let Some(id) = self.id {
            ACTIVE.lock().unwrap().remove(&id);
        }
    }
}

#[tauri::command]
pub fn cancel_download(request_id: u32) {
    if let Some(stop) = ACTIVE.lock().unwrap().get(&request_id) {
        stop.stopped.store(true, Ordering::Release);
        stop.changed.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancel_queued_writer_does_not_stop_owner_or_next_attempt() {
        tauri::async_runtime::block_on(async {
            let active = Operation::start(Some(701)).unwrap();
            let lock = writer("track-a").await;
            let queued = Operation::start(Some(702)).unwrap();
            assert!(Operation::start(Some(702)).is_err());
            let (result, ()) =
                futures_util::future::join(queued.stop.wait(writer("track-a")), async {
                    cancel_download(702)
                })
                .await;
            assert!(result.is_err());
            active.stop.check().unwrap();
            drop((lock, queued));
            let retry = Operation::start(Some(702)).unwrap();
            let _lock = retry.stop.wait(writer("track-a")).await.unwrap();
        });
    }
}
