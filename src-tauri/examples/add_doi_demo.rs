//! Add a DOI to an item, as Register does on the live system after Crossref accepts it:
//! `cargo run --example add_doi_demo -- BASE USER PASSWORD ITEM_UUID DOI`
use dspace_upload_app_lib::dspace::DSpace;

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut ds = DSpace::login(&a[1], &a[2], &a[3]).await.expect("login");
    ds.add_metadata(&a[4], "dc.identifier.doi", &format!("https://doi.org/{}", a[5])).await.expect("add");
    println!("added");
}
