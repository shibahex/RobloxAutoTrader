//! The page is embedded from ../web/dist. If it hasn't been built yet, put a
//! placeholder there so the server still compiles (and says what to do).

use std::path::Path;

fn main() {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    if !dist.join("index.html").exists() {
        std::fs::create_dir_all(&dist).expect("create web/dist");
        std::fs::write(
            dist.join("index.html"),
            "<!doctype html><meta charset=utf-8><title>Not built</title>\
             <p style=\"font:16px system-ui;margin:3rem\">The page isn't built yet. \
             Run <code>trunk build --release</code> in <code>site/web</code>, then \
             build the server again.</p>",
        )
        .expect("write placeholder");
    }
}
