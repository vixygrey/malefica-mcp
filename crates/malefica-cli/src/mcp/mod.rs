//! `malefica mcp`: the MCP server an agent host starts, on standard input and output.

mod instructions;
mod reply;
mod schema;
mod server;
mod session;
mod tools;

#[cfg(test)]
mod plain_tests;
#[cfg(test)]
mod test_place;

use rmcp::ServiceExt;
use rmcp::service::ServerInitializeError;
use rmcp::transport::stdio;

pub use tools::Place;

/// Serves the worktree `place` until the host closes standard input, which ends it
/// cleanly whether or not a request came first. When `place` is an
/// error, the server still starts, and every tool call is refused with it, so the agent
/// learns what to do next.
///
/// # Errors
///
/// Returns why the server could not start or stopped, with what to do next.
pub fn serve(place: Result<Place, String>) -> Result<(), String> {
    let session = session::new_session_id().map_err(|error| error.to_string())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| {
            format!("cannot start the MCP server's runtime: {error}; check the system's resources, then start it again")
        })?;
    runtime.block_on(async {
        let running = match server::Server::new(place, session).serve(stdio()).await {
            Ok(running) => running,
            // The host closed standard input before its first request, so there is
            // nothing to serve: a probe that starts the server and stops it.
            Err(ServerInitializeError::ConnectionClosed(_)) => return Ok(()),
            Err(error) => {
                return Err(format!(
                    "the MCP server could not start: {error}; check that the host speaks MCP on standard input and output"
                ));
            }
        };
        running.waiting().await.map_err(|error| {
            format!("the MCP server stopped unexpectedly: {error}; this is a bug in Malefica, so report it")
        })?;
        Ok(())
    })
}
