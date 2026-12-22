//! Compiles the C++ side of the benchmark (`cpp/**/*.cc`) against the libmata that `mata-sys` built.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
	for entry in fs::read_dir(dir).expect("cpp/ is readable") {
		let path = entry.expect("cpp/ is readable").path();
		if path.is_dir() {
			sources(&path, out);
		} else if path.extension().is_some_and(|ext| ext == "cc") {
			out.push(path);
		}
	}
}

fn main() {
	println!("cargo::rerun-if-changed=cpp");
	println!("cargo::rerun-if-env-changed=MATA_CMAKE_BUILD_TYPE");
	let include = env::var("DEP_MATA_INCLUDE").expect("mata-sys exports libmata's headers");
	let mut files = Vec::new();
	sources(Path::new("cpp"), &mut files);
	files.sort();
	let mut build = cc::Build::new();
	build
		.cpp(true)
		.std("c++23")
		.include(&include)
		.include("cpp")
		.files(&files)
		.warnings(false);
	// The headers must see libmata's assertions as libmata did.
	if !env::var("MATA_CMAKE_BUILD_TYPE").is_ok_and(|ty| ty.eq_ignore_ascii_case("Debug")) {
		build.define("NDEBUG", None);
	}
	build.compile("mata-core-bench-cpp");
	// The glue calls into libmata, so libmata has to come after it on the link line; mata-sys's own link
	//  of it comes before.
	println!("cargo::rustc-link-lib=static=mata");
	link_mimalloc();
}

/// Pulls the static malloc overrides even when only libc names are used by the benchmark.
/// An archive (not the amalgamated object) lets one definition serve the bridge and both engines.
fn link_mimalloc() {
	println!("cargo::rerun-if-env-changed=MIMALLOC_LIB_DIR");
	let dir = env::var_os("MIMALLOC_LIB_DIR")
		.map(PathBuf::from)
		.or_else(|| {
			let output = std::process::Command::new("pkg-config")
				.args(["--variable=libdir", "mimalloc"])
				.output()
				.ok()
				.filter(|output| output.status.success())?;
			Some(PathBuf::from(
				String::from_utf8_lossy(&output.stdout).trim(),
			))
		});
	let dir = dir
		.filter(|dir| dir.join("libmimalloc.a").is_file())
		.expect("libmimalloc.a not found; set MIMALLOC_LIB_DIR to the static library's directory");
	println!("cargo::rustc-link-search=native={}", dir.display());
	println!("cargo::rustc-link-lib=static=mimalloc");
	let symbol = if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
		"_mi_malloc"
	} else {
		"mi_malloc"
	};
	println!("cargo::rustc-link-arg-bins=-Wl,-u,{symbol}");
}
