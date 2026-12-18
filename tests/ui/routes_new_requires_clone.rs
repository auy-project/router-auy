use router_auy::adapter::Routes;

struct NoClone;

fn main() {
    let _ = Routes::new(NoClone);
}
