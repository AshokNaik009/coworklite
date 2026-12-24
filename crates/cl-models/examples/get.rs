//! Download one model without the app: `cargo run -p cl-models --example get -- <folder> <role>`
fn main() -> cl_types::Result<()> {
    let mut args = std::env::args().skip(1);
    let (Some(dir), Some(role)) = (args.next(), args.next()) else {
        return Err("Pass a folder and a model role".into());
    };
    cl_models::install(std::path::Path::new(&dir), &role, None)
}
