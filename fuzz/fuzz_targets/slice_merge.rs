//! Reads two slices from arbitrary bytes, split at the first empty line, and merges
//! them both ways. Merging never panics, and its result does not depend on order.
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
    let Some(split) = data.windows(2).position(|pair| pair == b"\n\n") else {
        return;
    };
    let (first, second) = (&data[..=split], &data[split + 2..]);
    let (Ok(a), Ok(b)) = (
        parse(&name_of(first), first),
        parse(&name_of(second), second),
    ) else {
        return;
    };
    let forward = merge([&a, &b]);
    let backward = merge([&b, &a]);
    assert_eq!(forward.is_ok(), backward.is_ok());
    if let (Ok(forward), Ok(backward)) = (forward, backward) {
        assert_eq!(forward, backward);
    }
});
