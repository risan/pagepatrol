//! Embeds the built dashboard and tracker (`web/dist`, see scripts/build-web.sh).
//! Every file is stored only gzipped: the pages stay in the binary's file, so the kernel can drop
//! them again, and nothing is compressed or copied while serving.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::GzEncoder;

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "css" => "text/css; charset=utf-8",
        "html" => "text/html; charset=utf-8",
        "ico" => "image/x-icon",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "txt" => "text/plain; charset=utf-8",
        "webp" => "image/webp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        other => panic!("no content type for .{other} files (web/dist/{path})"),
    }
}

fn collect(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();

        if path.is_dir() {
            collect(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=web/dist");

    let root = Path::new("web/dist");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut files = Vec::new();

    if root.is_dir() {
        collect(root, &mut files);
    } else {
        println!("cargo:warning=web/dist is missing: run scripts/build-web.sh to embed the dashboard");
    }

    files.sort();

    let mut table = String::from("static ASSETS: &[Asset] = &[\n");

    for (index, file) in files.iter().enumerate() {
        let path = file.strip_prefix(root).unwrap().to_str().unwrap();
        let packed = out.join(format!("asset-{index}.gz"));
        let mut encoder = GzEncoder::new(fs::File::create(&packed).unwrap(), Compression::best());

        encoder.write_all(&fs::read(file).unwrap()).unwrap();
        encoder.finish().unwrap();
        writeln!(
            table,
            "    Asset {{ path: {path:?}, content_type: {:?}, gzip: include_bytes!({packed:?}) }},",
            content_type(path)
        )
        .unwrap();
    }

    table.push_str("];\n");
    fs::write(out.join("assets.rs"), table).unwrap();
}
