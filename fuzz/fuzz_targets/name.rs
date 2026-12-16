//! The file name a slice's bytes claim in their header, shared by the targets.

/// The file name the bytes' header claims, so inputs can reach the entry lines, or
/// a fixed name when there is no such header.
pub fn name_of(data: &[u8]) -> String {
    let header = data.split(|byte| *byte == b'\n').next().unwrap_or_default();
    serde_json::from_slice::<serde_json::Value>(header)
        .ok()
        .and_then(|header| {
            Some(format!(
                "{}-{}-{}.jsonl",
                header.get("chain")?.as_str()?,
                header.get("from")?.as_u64()?,
                header.get("to")?.as_u64()?
            ))
        })
        .unwrap_or_else(|| format!("{}-0-0.jsonl", "0".repeat(32)))
}
