//! Log in with the app's own code and list the collections the account administers (read-only):
//! `cargo run --example check -- BASE USER PASSWORD_FILE`
use dspace_upload_app_lib::dspace::DSpace;

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pw = std::fs::read_to_string(&a[3]).expect("password file").trim().to_string();
    let t0 = std::time::Instant::now();
    let mut ds = DSpace::login(&a[1], &a[2], &pw).await.expect("login");
    let acc = ds.account().await.expect("account");
    println!("logged in as {} <{}> at {} ({:.1} s)", acc.name, acc.email, acc.base, t0.elapsed().as_secs_f64());
    println!("collections this account can submit to: {}", acc.collections.len());
    for c in acc.collections {
        let items = ds.items_in(&c.uuid).await.expect("items");
        println!("  {}  {}  ({} items visible)", c.uuid, c.name, items.len());
        for e in items.iter().take(5) {
            println!("      {}  sources {:?}", e.title, e.sources);
        }
    }
}
