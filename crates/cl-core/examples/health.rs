#[cfg(feature = "local")]
fn main() -> cl_types::Result<()> {
    let result = check();
    cl_core::shutdown();
    result
}

#[cfg(feature = "local")]
fn check() -> cl_types::Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = args.next().ok_or("Pass a weights directory")?;
    for role in args {
        println!("Checking {role}");
        println!(
            "{role}: {}",
            cl_core::load_verified(std::path::Path::new(&dir), &role)?
        );
    }
    Ok(())
}

#[cfg(not(feature = "local"))]
fn main() -> Result<(), String> {
    Err("Enable --features local".into())
}
