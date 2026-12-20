// Malefica's edit check for Oh My Pi, saved as .omp/hooks/pre/malefica-check-edit.ts by
// `malefica adapters install oh-my-pi`.
//
// Before an `edit` or `write` call runs, this asks `malefica check-edit`, which refuses
// an implementation edit that no open TDD cycle covers. Exit 2 blocks the call with
// Malefica's reason. When `malefica check-edit` cannot start, or ends any other way,
// the edit runs and Oh My Pi shows a warning (Malefica's host-adapters decision).
import { spawnSync } from "node:child_process";

interface ToolCallEvent {
  toolName: string;
  input: unknown;
}

interface Context {
  cwd: string;
  hasUI?: boolean;
  ui?: { notify(message: string, level: string): void };
  sessionManager?: { getSessionId(): string | undefined };
}

interface ExtensionAPI {
  on(
    event: "tool_call",
    handler: (
      event: ToolCallEvent,
      ctx: Context,
    ) => Promise<{ block: true; reason: string } | undefined>,
  ): void;
}

const EDIT_TOOLS = new Set(["edit", "write"]);

function warn(ctx: Context, message: string): void {
  if (ctx.hasUI && ctx.ui) ctx.ui.notify(message, "warning");
  else console.warn(message);
}

export default function (pi: ExtensionAPI): void {
  pi.on("tool_call", async (event, ctx) => {
    if (!EDIT_TOOLS.has(event.toolName)) return undefined;
    const result = spawnSync("malefica", ["check-edit", "--host", "oh-my-pi"], {
      cwd: ctx.cwd,
      input: JSON.stringify({
        cwd: ctx.cwd,
        session_id: ctx.sessionManager?.getSessionId(),
        tool_name: event.toolName,
        tool_input: event.input,
      }),
      encoding: "utf8",
      timeout: 30_000,
    });
    if (result.status === 2) {
      return { block: true, reason: result.stderr.trim() || "malefica check-edit blocked the edit" };
    }
    if (result.status !== 0) {
      const cause = result.error?.message ?? `exit ${result.status ?? result.signal}`;
      warn(ctx, `malefica check-edit did not run (${cause}), so this edit was not checked.`);
    }
    return undefined;
  });
}
