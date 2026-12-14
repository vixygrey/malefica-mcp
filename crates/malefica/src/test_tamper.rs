//! Tamperings with an evidence record's bytes, for property tests: truncation, a
//! cut inside a line, a removed line, and a changed byte.
use proptest::prelude::*;

/// A tampering with the record's lines.
#[derive(Debug, Clone)]
pub enum Tamper {
    /// Keep only the first complete lines, at least the `opened` entry.
    Truncate { keep: prop::sample::Index },
    /// Cut the file inside a line after the first.
    CutMidLine { at: prop::sample::Index },
    /// Remove one line.
    Remove { line: prop::sample::Index },
    /// Change one byte to another printable ASCII byte.
    Edit { at: prop::sample::Index, byte: u8 },
}

pub fn tamper() -> impl Strategy<Value = Tamper> {
    prop_oneof![
        any::<prop::sample::Index>().prop_map(|keep| Tamper::Truncate { keep }),
        any::<prop::sample::Index>().prop_map(|at| Tamper::CutMidLine { at }),
        any::<prop::sample::Index>().prop_map(|line| Tamper::Remove { line }),
        (any::<prop::sample::Index>(), 0x20_u8..0x7f)
            .prop_map(|(at, byte)| Tamper::Edit { at, byte }),
    ]
}

/// Applies `tamper` to the record's bytes, or returns `None` when it would change
/// nothing.
pub fn apply(bytes: &[u8], tamper: &Tamper) -> Option<Vec<u8>> {
    let lines: Vec<&[u8]> = bytes
        .strip_suffix(b"\n")
        .unwrap_or(bytes)
        .split(|byte| *byte == b'\n')
        .collect();
    let join = |lines: &[&[u8]]| {
        let mut joined = lines.join(&b'\n');
        if !lines.is_empty() {
            joined.push(b'\n');
        }
        joined
    };
    match tamper {
        // Removing every line deletes the record, which reads as a new, empty one.
        // `record verify` catches that against the heads in commit trailers, so the
        // cut here always keeps the `opened` entry.
        Tamper::Truncate { keep } => Some(join(&lines[..1 + keep.index(lines.len() - 1)])),
        Tamper::CutMidLine { at } => {
            let first_line = lines[0].len() + 1;
            let cut = first_line + at.index(bytes.len() - 1 - first_line);
            (bytes[cut - 1] != b'\n').then(|| bytes[..cut].to_vec())
        }
        Tamper::Remove { line } => {
            let mut kept = lines.clone();
            kept.remove(line.index(lines.len()));
            Some(join(&kept))
        }
        Tamper::Edit { at, byte } => {
            let index = at.index(bytes.len());
            (bytes[index] != *byte && bytes[index] != b'\n').then(|| {
                let mut edited = bytes.to_vec();
                edited[index] = *byte;
                edited
            })
        }
    }
}
