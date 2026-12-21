// invariant: asset.cache.immutable
// expected: consumidor não pode fabricar CachePlan com immutable=true
use router_auy::contract::{CachePlan, Visibility};

const CACHE: CachePlan = CachePlan {
    visibility: Visibility::Public,
    max_age: None,
    s_maxage: None,
    immutable: true,
    cache_version: None,
    version: "v1",
    last_modified: None,
};

fn main() {
    let _ = CACHE;
}
