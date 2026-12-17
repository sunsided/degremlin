#![no_main]

//! The CST parser never panics, and its tree holds every input byte.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(source) = std::str::from_utf8(data) {
        let cst = degremlin::parse_cst(source);
        assert_eq!(cst.tree.to_string(), source, "the CST lost input bytes");
    }
});
