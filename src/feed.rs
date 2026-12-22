//! News from Frigate's event socket, for features that act on it in Rust. With nobody subscribed, publishing one costs a lock.

use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub enum News<'a> {
    /// A review update: {type, before, after}.
    Review(&'a Value),
    /// The socket is connected, for the first time or again.
    Connected,
}

type Listener = Box<dyn Fn(&News) + Send>;

static LISTENERS: Mutex<Vec<(u64, Listener)>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(0);

/// Listens until dropped.
pub struct Subscription(u64);

impl Drop for Subscription {
    fn drop(&mut self) {
        crate::sync::lock(&LISTENERS).retain(|(id, _)| *id != self.0);
    }
}

/// Call `listener` with each piece of news, on the Qt
/// thread. It must be quick, and not subscribe or unsubscribe.
pub fn subscribe(listener: impl Fn(&News) + Send + 'static) -> Subscription {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    crate::sync::lock(&LISTENERS).push((id, Box::new(listener)));
    Subscription(id)
}

pub fn publish(news: &News) {
    for (_, listener) in crate::sync::lock(&LISTENERS).iter() {
        listener(news);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_updates_until_dropped() {
        let (tx, rx) = std::sync::mpsc::channel();
        let subscription = subscribe(move |u| {
            if let News::Review(u) = u {
                let _ = tx.send((*u).clone());
            }
        });
        publish(&News::Review(&Value::from("feed test")));
        assert!(rx.iter().next().is_some());
        drop(subscription);
        // The listener, and its sender, are gone.
        assert!(rx.iter().next().is_none());
    }
}
