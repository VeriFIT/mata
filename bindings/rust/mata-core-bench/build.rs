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
	println!("cargo::rustc-check-cfg=cfg(mata_generator_support, mata_libcpp)");
	println!("cargo::rerun-if-changed=cpp");
	println!("cargo::rerun-if-env-changed=MATA_CMAKE_BUILD_TYPE");
	// Documentation needs no native code, matching `mata-sys`; `rustdoc` never links the externs.
	if env::var_os("DOCS_RS").is_some() {
		return;
	}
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
	// Emscripten: libmata throws with WebAssembly exceptions (mata-sys sets `-fwasm-exceptions`); the
	// glue's try/catch can only interoperate with them when compiled the same way.
	if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "emscripten") {
		build.flag("-fwasm-exceptions");
	}
	if env::var("DEP_MATA_SYS_HAS_GENERATOR_SUPPORT").as_deref() == Ok("1") {
		println!("cargo::rustc-cfg=mata_generator_support");
	}
	// macOS and Emscripten compile the C++ side with libc++ (the only stdlib clang defaults to there,
	//  and the only one Emscripten ships): its containers and algorithms permute SparseSet insertion
	//  order and draw from `uniform_int_distribution` differently than the libstdc++ behavior the
	//  mata-core sort and generator code mimics, so differential tests have to normalize there.
	if matches!(
		env::var("CARGO_CFG_TARGET_OS").as_deref(),
		Ok("emscripten" | "macos")
	) {
		println!("cargo::rustc-cfg=mata_libcpp");
	}
	build.compile("mata-core-bench-cpp");
	// The glue calls into libmata, so libmata has to come after it on the link line; mata-sys's own link
	//  of it comes before.
	println!("cargo::rustc-link-lib=static=mata");
	link_mimalloc();
}

/// Links the same allocator `mata-sys` linked, after this crate's own `libmata.a`: the glue objects
/// pulled from it need the malloc overrides, and an archive already processed is not revisited.
/// Without any (`MATA_USE_MIMALLOC=OFF` or Emscripten), nothing to link.
fn link_mimalloc() {
	let (Ok(dir), Ok(kind)) = (
		env::var("DEP_MATA_MIMALLOC_LIBDIR"),
		env::var("DEP_MATA_MIMALLOC_KIND"),
	) else {
		return;
	};
	println!("cargo::rustc-link-search=native={dir}");
	println!("cargo::rustc-link-lib={kind}=mimalloc");
	let symbol = if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
		"_mi_malloc"
	} else {
		"mi_malloc"
	};
	println!("cargo::rustc-link-arg-bins=-Wl,-u,{symbol}");
}
