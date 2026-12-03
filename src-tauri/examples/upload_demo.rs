//! Headless check of the upload code: `cargo run --example upload_demo -- BASE USER PASSWORD COLLECTION FILE`
use dspace_upload_app_lib::dspace::DSpace;

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut ds = DSpace::login(&a[1], &a[2], &a[3]).await.expect("login");
    let acc = ds.account().await.expect("account");
    println!("{} <{}>: can submit to {} collections", acc.name, acc.email, acc.collections.len());
    let path = std::path::Path::new(&a[5]);
    let title = path.file_stem().unwrap().to_string_lossy();
    let u = ds
        .upload(&a[4], path, &title, "File last modified: (test from upload_demo)", &[("dc.date.issued", "2211"), ("dc.type", "Other")])
        .await
        .expect("upload");
    println!("item {} handle {:?} archived {} bitstream {} md5 {:?}", u.item, u.handle, u.archived, u.bitstream, u.checksum);
}
