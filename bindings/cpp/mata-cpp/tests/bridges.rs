//! The C++ code in `bindings/cpp/src/ffi/bridge`, a header and a source for each module of this crate that has a
//! bridge.
//!
//! The files are committed, so that a build of libmata needs no tool for them. With the variable `WRITE_BRIDGES`, the
//! test writes them anew.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::{env, fs};

use cxx_gen::Opt;

/// The texts of the files in a folder that have one of the extensions, by their names.
fn read(folder: &Path, extensions: &[&str]) -> BTreeMap<String, String> {
	let files = fs::read_dir(folder)
		.unwrap()
		.map(|file| file.unwrap().path());

	let texts = files
		.filter(|path| {
			extensions
				.iter()
				.any(|extension| path.extension() == Some(extension.as_ref()))
		})
		.map(|path| {
			let name = path.file_name().unwrap().to_str().unwrap().to_owned();
			// Git can check out a text with the line ends of Windows.
			let text = fs::read_to_string(path).unwrap().replace("\r\n", "\n");

			(name, text)
		});

	texts.collect()
}

/// The text of a file that is made from `module`.
fn finish(module: &str, code: Vec<u8>) -> String {
	const BOXES: &str = "\nnamespace rust {\n";

	let code = String::from_utf8(code).unwrap();
	let mut text = format!(
		"// Made from bindings/cpp/mata-cpp/src/{module}.rs by the test `bridges` of that crate. Do not edit.\n"
	);

	// The class for boxes does not pass this warning.
	if code.contains(BOXES) {
		let ignored = format!(
			"\n#pragma GCC diagnostic push\n#pragma GCC diagnostic ignored \"-Weffc++\"{BOXES}"
		);
		text += &code.replacen(BOXES, &ignored, 1);
		text += "#pragma GCC diagnostic pop\n";
	} else {
		text += &code;
	}

	text
}

#[test]
fn committed_code() {
	let package = Path::new(env!("CARGO_MANIFEST_DIR"));
	let folder = package.join("../src/ffi/bridge");
	let mut expected = BTreeMap::new();

	for (file, source) in read(&package.join("src"), &["rs"]) {
		if source.contains("\n#[cxx::bridge") {
			let module = file.trim_end_matches(".rs");
			let code =
				cxx_gen::generate_header_and_cc(source.parse().unwrap(), &Opt::default()).unwrap();
			expected.insert(format!("{module}.hh"), finish(module, code.header));
			expected.insert(format!("{module}.cc"), finish(module, code.implementation));
		}
	}

	let committed = read(&folder, &["hh", "cc"]);
	let stale = committed
		.keys()
		.chain(expected.keys())
		.filter(|&file| committed.get(file) != expected.get(file))
		.collect::<BTreeSet<_>>();

	if env::var_os("WRITE_BRIDGES").is_none() {
		assert!(
			stale.is_empty(),
			"{stale:?} in bindings/cpp/src/ffi/bridge do not fit the bridges. Write them with \
			 `WRITE_BRIDGES=1 cargo test -p mata-cpp --test bridges`."
		);
	}

	for file in stale {
		let path = folder.join(file);

		match expected.get(file) {
			Some(text) => fs::write(path, text).unwrap(),
			None => fs::remove_file(path).unwrap(),
		}
	}
}
