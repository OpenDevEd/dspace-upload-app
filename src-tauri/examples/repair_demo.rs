//! Repair check: `cargo run --example repair_demo -- BASE USER PASSWORD ITEM_UUID FILE`
//! Shows whether the item has a file, attaches FILE if not, and shows the result.
use dspace_upload_app_lib::dspace::DSpace;

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut ds = DSpace::login(&a[1], &a[2], &a[3]).await.expect("login");
    let (has, bundle, handle) = ds.item_file(&a[4]).await.expect("item");
    println!("before: has file {has}, ORIGINAL bundle {bundle:?}, handle {handle:?}");
    if !has {
        let u = ds.attach_file(&a[4], bundle, std::path::Path::new(&a[5])).await.expect("attach");
        println!("repaired: handle {:?} bitstream {} md5 {:?}", u.handle, u.bitstream, u.checksum);
    }
    let (has, _, _) = ds.item_file(&a[4]).await.expect("item");
    println!("after: has file {has}");
}
