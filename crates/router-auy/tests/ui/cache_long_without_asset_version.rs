// invariant: asset.cache.immutable
// expected: cache longo sem AssetVersion não compila
use std::time::Duration;

use router_auy::contract::CachePlan;

const CACHE: CachePlan = CachePlan::versioned(Duration::from_secs(90_000), "v1");

fn main() {
    let _ = CACHE;
}
