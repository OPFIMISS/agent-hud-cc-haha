use crate::brand::{read, Brand, Engine, Kind, Sessions};

pub static BRAND: Brand = Brand {
    id: "cc-haha",
    name: "Claude haha",
    engines: &[Engine {
        kind: Kind::Desktop,
        id: "cc-haha",
        name: "Claude haha",
        found: &super::DISCOVERY,
        ways: &[&read::FILES],
        fittings: &[],
    }],
    sessions: Sessions::Apart,
    agents: None,
    quota: &[],
};
