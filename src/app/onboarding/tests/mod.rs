use super::{Proposal, ProposalReply, Reply};
use crate::app::{BoxRef, State};
use crate::prefs::Prefs;
use std::sync::Arc;

mod conversation;
mod create;
mod github;
mod proposal;
mod staging;

fn reply(s: &State, found: Option<Proposal>) -> ProposalReply {
    let agent = s.shell.onboarding.agent.clone().unwrap_or_else(|| BoxRef::new("demo", "demo-api"));
    reply_for(s, agent, s.shell.onboarding.attempt, found)
}

impl ProposalReply {
    fn with_generation(mut self, generation: u64) -> Self {
        self.generation = generation;
        self
    }
}

fn reply_for(s: &State, target: BoxRef, attempt: u64, found: Option<Proposal>) -> ProposalReply {
    let generation = s.hosts[0].generation;
    ProposalReply { target, generation, attempt, result: Ok((found, String::new(), Default::default())) }
}

fn ready() -> Proposal {
    Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap()
}

fn two_computers() -> State {
    let lab = crate::app::Host::new(
        "lab",
        "Lab",
        "demo://",
        true,
        std::sync::Arc::new(crate::client::DemoClient::new(false)),
    );
    let mut s = State::new(vec![crate::hosts::demo(), lab], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    s
}

fn started_on(s: &State, host: &str, result: crate::client::Result<crate::model::Sandbox>) -> Reply {
    Reply {
        host: host.into(),
        harness: "demo-harness".into(),
        generation: s.host(host).unwrap().generation,
        with_api: true,
        picks: s.shell.onboarding.picks,
        result,
    }
}

fn tagged_boxes(s: &State, host: &str) -> usize {
    s.host(host).unwrap().boxes.iter().filter(|b| b.tag(crate::app::onboarding::TAG).is_some()).count()
}
