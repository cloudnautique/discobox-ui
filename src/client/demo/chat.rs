//! The chat lane's demo (Act 6): a manager's conversation, served from the same recording the
//! replay tests use (`tests/fixtures/act6/chat/`), so `--demo`, the scenes and CI show what a real
//! agent sent. Any box answers with it for now; the lane picks which.

use super::{DemoClient, Inner};
use crate::client::replay::{DEMO_CHAT, Recording, ReplayClient};
use crate::client::{Request, Result};

impl DemoClient {
    pub(super) fn chat(inner: &mut Inner, request: &Request) -> Result<Vec<u8>> {
        let replay = inner.chat.get_or_insert_with(|| {
            ReplayClient::new(Recording::parse(DEMO_CHAT).expect("the demo's recording parses"))
        });
        replay.answer(request)
    }
}
