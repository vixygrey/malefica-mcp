//! The MCP server and its six tools (ADR-0001, decided on #13).
//!
//! Each call runs its tool on a blocking thread, because the tools wait on git, the
//! gate commands, and file locks. Cancelling a call stops its gate run, which records
//! nothing.

use std::sync::Arc;

use malefica::cancel::Cancel;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::tool::schema_for_output;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, Implementation, ServerCapabilities, ServerConfig};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, ServerHandler, tool, tool_handler, tool_router};

use super::instructions::INSTRUCTIONS;
use super::reply::Reply;
use super::schema::{
    ReadRecordInput, ReadRecordOutput, RecordBugInput, RecordBugOutput, RecordTaskInput,
    RecordTaskOutput, StatusOutput, TddCycleInput, TddCycleOutput, VerifyGateOutput,
};
use super::session::client_name;
use super::tools::{self, Caller, Place, READ_RECORD_ADVICE};

const TDD_CYCLE: &str = "Run one TDD step: Malefica runs the project's test command itself and records what it observed. `red` needs a key, the implementation files the cycle is for, and the test file, and passes only when the test runs and fails. `green` and `refactor` run red's test, which must pass. A step counts only when no file changed while the test ran.";

const VERIFY_GATE: &str = "Run every verify command in the project's settings and record what Malefica observed. A commit is refused unless a passing run observed exactly the content being committed, so run this before committing, after the last change.";

const RECORD_TASK: &str = "Record a task, with the requirement IDs it traces to. Its key, which defaults to its name, is the key to use for its TDD cycles.";

const RECORD_BUG: &str = "Record a bug, linked to the red step that ran its regression test. Run red for the regression test first, then pass that entry's seq.";

const READ_RECORD: &str = "Read entries from this worktree's evidence record, oldest first, filtered by kind, grouping key, and seq range, a page at a time.";

const STATUS: &str = "Show whether the project's commands are trusted, where the settings come from, whether settings changes are waiting for a merge, the open TDD cycles, the gate queue, and the record's last entry.";

/// The advice when a gate run's result is over the size cap.
const GATE_ADVICE: &str =
    "the run is recorded; read its entry with `malefica_read_record` and its `from_seq`";

/// The advice when a small, fixed-size result is over the size cap, which cannot happen.
const SMALL_ADVICE: &str =
    "a result this small cannot reach the limit, so this is a bug in Malefica; report it";

/// The advice when the status is over the size cap: many open cycles with many files.
const STATUS_ADVICE: &str =
    "read the open cycles' red steps with `malefica_read_record` and `kind` `tdd_step` instead";

/// The server for one worktree.
#[derive(Clone)]
pub struct Server {
    /// The worktree, or why the server cannot serve one, with what to do.
    place: Arc<Result<Place, String>>,
    /// This process's session ID.
    session: Arc<str>,
    tool_router: ToolRouter<Self>,
}

#[tool_router(router = tool_router)]
impl Server {
    pub fn new(place: Result<Place, String>, session: String) -> Self {
        Self {
            place: Arc::new(place),
            session: session.into(),
            tool_router: Self::tool_router(),
        }
    }

    fn caller(&self, context: &RequestContext<RoleServer>) -> Caller {
        Caller {
            session: self.session.to_string(),
            client: client_name(
                context
                    .client_info()
                    .as_ref()
                    .map(|info| info.name.as_str()),
            ),
        }
    }

    /// Runs `work` on a blocking thread, stopping it when the call is cancelled.
    async fn run(
        &self,
        context: &RequestContext<RoleServer>,
        advice: &'static str,
        work: impl FnOnce(&Place, &Cancel) -> Reply + Send + 'static,
    ) -> CallToolResult {
        let place = Arc::clone(&self.place);
        let cancel = Cancel::new();
        let stop = cancel.clone();
        let mut handle = tokio::task::spawn_blocking(move || match place.as_ref() {
            Ok(place) => work(place, &stop),
            Err(message) => Reply::Refusal(message.clone()),
        });
        let joined = tokio::select! {
            joined = &mut handle => joined,
            () = context.ct.cancelled() => {
                cancel.cancel();
                handle.await
            }
        };
        match joined {
            Ok(reply) => reply.into_result(advice),
            Err(error) => Reply::Refusal(format!(
                "the tool stopped before it finished: {error}; this is a bug in Malefica, so report it"
            ))
            .into_result(advice),
        }
    }

    #[tool(
        name = "malefica_tdd_cycle",
        description = TDD_CYCLE,
        output_schema = schema_for_output::<TddCycleOutput>(),
        annotations(read_only_hint = false, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn tdd_cycle(
        &self,
        Parameters(input): Parameters<TddCycleInput>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        let caller = self.caller(&context);
        self.run(&context, GATE_ADVICE, move |place, cancel| {
            tools::tdd_cycle(place, &caller, &input, cancel)
        })
        .await
    }

    #[tool(
        name = "malefica_verify_gate",
        description = VERIFY_GATE,
        output_schema = schema_for_output::<VerifyGateOutput>(),
        annotations(read_only_hint = false, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn verify_gate(&self, context: RequestContext<RoleServer>) -> CallToolResult {
        let caller = self.caller(&context);
        self.run(&context, GATE_ADVICE, move |place, cancel| {
            tools::verify_gate(place, &caller, cancel)
        })
        .await
    }

    #[tool(
        name = "malefica_record_task",
        description = RECORD_TASK,
        output_schema = schema_for_output::<RecordTaskOutput>(),
        annotations(read_only_hint = false, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn record_task(
        &self,
        Parameters(input): Parameters<RecordTaskInput>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        let caller = self.caller(&context);
        self.run(&context, SMALL_ADVICE, move |place, _| {
            tools::record_task(place, &caller, &input)
        })
        .await
    }

    #[tool(
        name = "malefica_record_bug",
        description = RECORD_BUG,
        output_schema = schema_for_output::<RecordBugOutput>(),
        annotations(read_only_hint = false, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn record_bug(
        &self,
        Parameters(input): Parameters<RecordBugInput>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        let caller = self.caller(&context);
        self.run(&context, SMALL_ADVICE, move |place, _| {
            tools::record_bug(place, &caller, &input)
        })
        .await
    }

    #[tool(
        name = "malefica_read_record",
        description = READ_RECORD,
        output_schema = schema_for_output::<ReadRecordOutput>(),
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn read_record(
        &self,
        Parameters(input): Parameters<ReadRecordInput>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        self.run(&context, READ_RECORD_ADVICE, move |place, _| {
            tools::read_record(place, &input)
        })
        .await
    }

    #[tool(
        name = "malefica_status",
        description = STATUS,
        output_schema = schema_for_output::<StatusOutput>(),
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn status(&self, context: RequestContext<RoleServer>) -> CallToolResult {
        let caller = self.caller(&context);
        self.run(&context, STATUS_ADVICE, move |place, _| {
            tools::status(place, &caller)
        })
        .await
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("malefica", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

#[cfg(test)]
#[path = "server_tests.rs"]
pub(super) mod tests;
