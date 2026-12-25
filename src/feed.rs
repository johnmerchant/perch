use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub enum News<'a> {
    Review(&'a Value),
    Connected,
}

type Listener = Box<dyn Fn(&News) + Send>;

static LISTENERS_LOCKED_WHILE_CALLED: Mutex<Vec<(u64, Listener)>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(0);

pub struct Subscription(u64);

impl Drop for Subscription {
    fn drop(&mut self) {
        crate::sync::lock(&LISTENERS_LOCKED_WHILE_CALLED).retain(|(id, _)| *id != self.0);
    }
}

pub fn subscribe(listener: impl Fn(&News) + Send + 'static) -> Subscription {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    crate::sync::lock(&LISTENERS_LOCKED_WHILE_CALLED).push((id, Box::new(listener)));
    Subscription(id)
}

pub fn publish(news: &News) {
    for (_, listener) in crate::sync::lock(&LISTENERS_LOCKED_WHILE_CALLED).iter() {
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
        let listener_and_its_sender_are_gone = rx.iter().next().is_none();
        assert!(listener_and_its_sender_are_gone);
    }
}
