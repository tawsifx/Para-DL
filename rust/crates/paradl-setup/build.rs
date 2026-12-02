use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=PARADL_SETUP_PAYLOAD");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR set by Cargo"));
    let payload_dest = out_dir.join("payload.zip");

    if let Ok(src) = env::var("PARADL_SETUP_PAYLOAD") {
        let src_path = PathBuf::from(&src);
        println!("cargo:rerun-if-changed={}", src_path.display());
        fs::copy(&src_path, &payload_dest).expect("copy PARADL_SETUP_PAYLOAD into OUT_DIR");
    } else {
        fs::write(&payload_dest, b"").expect("write empty placeholder payload.zip");
    }
}
