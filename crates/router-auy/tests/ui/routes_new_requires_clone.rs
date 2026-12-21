// invariant: route.state.clone_bound
// expected: estado de Routes::new precisa ser Clone; NoClone falha
use router_auy::adapter::Routes;

struct NoClone;

fn main() {
    let _ = Routes::new(NoClone);
}
