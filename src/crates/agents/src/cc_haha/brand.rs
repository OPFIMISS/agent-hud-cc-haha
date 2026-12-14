use crate::brand::{read, Brand, Can, Engine, Kind, Means, Sessions, Way};

static MESSAGES: Way = Way::new(Means::Queue, &[Can::TurnEnd, Can::Idle]);

pub static BRAND: Brand = Brand {
    id: "cc-haha",
    name: "Claude haha",
    engines: &[Engine {
        kind: Kind::Desktop,
        id: "cc-haha",
        name: "Claude haha",
        found: &super::DISCOVERY,
        ways: &[&read::FILES, &MESSAGES],
        fittings: &[],
    }],
    sessions: Sessions::Apart,
    agents: None,
    quota: &[],
};
