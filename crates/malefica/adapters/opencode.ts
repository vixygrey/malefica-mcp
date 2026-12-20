// Malefica's edit check for OpenCode, saved as .opencode/plugins/malefica-check-edit.ts
// by `malefica adapters install opencode`.
//
// Before an `edit`, `write`, or `patch` call runs, this asks `malefica check-edit`,
// which refuses an implementation edit that no open TDD cycle covers. Exit 2 blocks the
// call by throwing Malefica's reason. When `malefica check-edit` cannot start, or ends
// any other way, the edit runs with a warning (Malefica's host-adapters decision).
//
// It is an OpenCode plugin in the current API, which reads a default export's `id` and
// `setup`, so it imports nothing from OpenCode.
import { spawnSync } from "node:child_process";

interface ToolExecuteBefore {
  tool: string;
  input: unknown;
}

interface PluginContext {
  location: { directory: string };
  tool: {
    hook(
      name: "execute.before",
      callback: (event: ToolExecuteBefore) => Promise<void> | void,
    ): Promise<unknown>;
  };
}

const EDIT_TOOLS = new Set(["edit", "write", "patch"]);

export default {
  id: "malefica.check-edit",
  async setup(ctx: PluginContext): Promise<void> {
    await ctx.tool.hook("execute.before", (event) => {
      if (!EDIT_TOOLS.has(event.tool)) return;
      const directory = ctx.location.directory;
      const result = spawnSync("malefica", ["check-edit", "--host", "opencode"], {
        cwd: directory,
        input: JSON.stringify({
          cwd: directory,
          tool_name: event.tool,
          tool_input: event.input,
        }),
        encoding: "utf8",
        timeout: 30_000,
      });
      if (result.status === 2) {
        throw new Error(result.stderr.trim() || "malefica check-edit blocked the edit");
      }
      if (result.status !== 0) {
        const cause = result.error?.message ?? `exit ${result.status ?? result.signal}`;
        console.warn(`malefica check-edit did not run (${cause}), so this edit was not checked.`);
      }
    });
  },
};
