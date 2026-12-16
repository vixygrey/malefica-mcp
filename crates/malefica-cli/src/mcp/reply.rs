//! Tool results: structured content matching the tool's output schema with a plain
//! summary beside it, or a refusal saying what to do next, kept under a size cap that
//! refuses rather than cuts (decided on #13, ported from TrueNorth's `tools/result.rs`).

use rmcp::model::{CallToolResult, ContentBlock};
use serde::Serialize;
use serde_json::Value;

/// The most tokens a result may hold.
pub const MAX_RESULT_TOKENS: usize = 25_000;

/// The characters counted as one token. It needs no tokenizer and no model's
/// vocabulary, and it is what TrueNorth counted.
const CHARS_PER_TOKEN: usize = 4;

/// What a tool call produced.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// A result matching the tool's output schema. `failed` marks a run that was
    /// observed and recorded but did not pass, which is sent with `isError`.
    Answer {
        output: Value,
        summary: String,
        failed: bool,
    },
    /// Nothing was recorded, or the run could not be observed, and why, with what to
    /// do next.
    Refusal(String),
    /// The call was cancelled, so its run was stopped and nothing was recorded.
    Cancelled(String),
}

impl Reply {
    /// A result from `output`, which serializes to the tool's output schema.
    pub fn answer<T: Serialize>(output: &T, summary: String, failed: bool) -> Self {
        match serde_json::to_value(output) {
            Ok(output) => Self::Answer {
                output,
                summary,
                failed,
            },
            Err(error) => Self::Refusal(format!(
                "cannot write the result as JSON: {error}; this is a bug in Malefica, so report it"
            )),
        }
    }

    /// The MCP result, or a refusal naming `advice` when the result is over
    /// [`MAX_RESULT_TOKENS`].
    pub fn into_result(self, advice: &str) -> CallToolResult {
        match self {
            Self::Answer {
                output,
                summary,
                failed,
            } => {
                let tokens =
                    estimate_tokens(summary.chars().count() + output.to_string().chars().count());
                if tokens > MAX_RESULT_TOKENS {
                    return refusal(format!(
                        "the result is about {tokens} tokens, over the {MAX_RESULT_TOKENS}-token limit, so it was not sent; {advice}"
                    ));
                }
                let mut result = CallToolResult::structured(output);
                result.content = vec![ContentBlock::text(summary)];
                result.is_error = Some(failed);
                result
            }
            Self::Refusal(message) | Self::Cancelled(message) => refusal(message),
        }
    }
}

fn refusal(message: String) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message)])
}

/// The tokens `chars` characters are counted as.
pub fn estimate_tokens(chars: usize) -> usize {
    chars.div_ceil(CHARS_PER_TOKEN)
}

#[cfg(test)]
#[path = "reply_tests.rs"]
mod tests;
