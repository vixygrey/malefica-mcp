//! Reads arbitrary bytes as a slice. Reading never panics, and a slice that reads
//! writes back to exactly the same bytes, because a slice has one byte form, and
//! merges on its own, because it verifies as a chain.
//!
//! `crates/malefica/tests/fuzz_inputs.rs` checks the same properties on every seed
//! and regression input with a stable compiler; change both together.
#![no_main]

use libfuzzer_sys::fuzz_target;

#[path = "name.rs"]
mod name;
use malefica::slice::{merge, parse};
use name::name_of;

fuzz_target!(|data: &[u8]| {
    let name = name_of(data);
    if let Ok(slice) = parse(&name, data) {
        assert_eq!(slice.to_bytes().expect("a read slice encodes"), data);
        assert_eq!(slice.file_name(), name);
        merge([&slice]).expect("a slice that reads merges on its own");
    }
});
