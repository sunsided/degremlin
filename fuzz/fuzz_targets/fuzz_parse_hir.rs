#![no_main]

//! The HIR lowering never panics.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(source) = std::str::from_utf8(data)
        && let Ok(query) = degremlin::parse(source)
    {
        let _ = degremlin::hir::lower(&query);
    }
});
