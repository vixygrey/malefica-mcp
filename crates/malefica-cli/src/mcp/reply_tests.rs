//! Tests for tool results and the size cap.

use serde_json::json;

use super::*;

fn text(result: &CallToolResult) -> &str {
    &result.content[0].as_text().unwrap().text
}

#[test]
fn an_answer_carries_its_output_and_its_summary() {
    let result = Reply::answer(&json!({"seq": 3}), "entry 3".to_string(), false).into_result("");
    assert_eq!(result.structured_content, Some(json!({"seq": 3})));
    assert_eq!(result.content.len(), 1);
    assert_eq!(text(&result), "entry 3");
    assert_eq!(result.is_error, Some(false));
}

#[test]
fn a_failed_run_is_an_error_result_that_keeps_its_output() {
    let result =
        Reply::answer(&json!({"passed": false}), "failed".to_string(), true).into_result("");
    assert_eq!(result.is_error, Some(true));
    assert_eq!(result.structured_content, Some(json!({"passed": false})));
}

#[test]
fn a_refusal_is_an_error_result_with_only_its_message() {
    let result = Reply::Refusal("do this next".to_string()).into_result("");
    assert_eq!(result.is_error, Some(true));
    assert_eq!(result.structured_content, None);
    assert_eq!(text(&result), "do this next");
}

#[test]
fn a_cancelled_call_is_an_error_result_with_only_its_message() {
    let result = Reply::Cancelled("nothing was recorded".to_string()).into_result("");
    assert_eq!(result.is_error, Some(true));
    assert_eq!(result.structured_content, None);
    assert_eq!(text(&result), "nothing was recorded");
}

#[test]
fn tokens_are_four_characters_each_rounded_up() {
    assert_eq!(estimate_tokens(0), 0);
    assert_eq!(estimate_tokens(1), 1);
    assert_eq!(estimate_tokens(4), 1);
    assert_eq!(estimate_tokens(5), 2);
}

#[test]
fn a_result_over_the_cap_is_refused_whole_and_names_the_advice() {
    // The output `"..."` adds two quote characters to the summary's one.
    let fits = MAX_RESULT_TOKENS * 4 - 3;
    let result = Reply::answer(&"é".repeat(fits), "s".to_string(), false).into_result("page");
    assert_eq!(result.is_error, Some(false));
    let over = Reply::answer(&"é".repeat(fits + 1), "s".to_string(), false)
        .into_result("read fewer entries");
    assert_eq!(over.is_error, Some(true));
    assert_eq!(over.structured_content, None);
    assert_eq!(
        text(&over),
        "the result is about 25001 tokens, over the 25000-token limit, so it was not sent; read fewer entries"
    );
}
