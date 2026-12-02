//! Small JPEG previews of each feed (and of the reader's video) for the app
//! and phones. Nothing is drawn while nobody is watching.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

pub type Jpeg = Option<Arc<Vec<u8>>>;

#[derive(Default)]
pub struct PreviewHub {
    slots: Mutex<HashMap<String, watch::Sender<Jpeg>>>,
}

impl PreviewHub {
    fn sender(&self, id: &str) -> watch::Sender<Jpeg> {
        let mut slots = self.slots.lock().unwrap();
        slots.entry(id.to_string()).or_insert_with(|| watch::channel(None).0).clone()
    }

    /// Is anyone watching this preview?
    pub fn wanted(&self, id: &str) -> bool {
        self.slots.lock().unwrap().get(id).map(|s| s.receiver_count() > 0).unwrap_or(false)
    }

    pub fn publish(&self, id: &str, jpeg: Vec<u8>) {
        self.sender(id).send_replace(Some(Arc::new(jpeg)));
    }

    /// Clear a preview (its feed stopped).
    pub fn clear(&self, id: &str) {
        if let Some(s) = self.slots.lock().unwrap().get(id) {
            s.send_replace(None);
        }
    }

    pub fn latest(&self, id: &str) -> Jpeg {
        self.slots.lock().unwrap().get(id).and_then(|s| s.borrow().clone())
    }

    pub fn watch(&self, id: &str) -> watch::Receiver<Jpeg> {
        self.sender(id).subscribe()
    }
}
