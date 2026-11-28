/**
 * WShort SDK — scaffold.
 * Surface is specified in docs/API_SPECIFICATION.md §9.
 */

export interface ExecutionResult {
  opId: string;
  command: string;
  status: "ok" | "partial" | "failed" | "cancelled" | "skipped";
  changed: boolean;
  durationMs: number;
}

export class WShortError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly traceId: string,
    readonly retryable = false,
  ) {
    super(message);
    this.name = "WShortError";
  }
}

/** Transport is injected: Tauri IPC in the desktop app, JSON-RPC over HTTP in the add-in. */
export interface Transport {
  call<T>(method: string, params?: unknown): Promise<T>;
}

export function createClient(transport: Transport) {
  return {
    capabilities: async () => transport.call<string[]>("system.capabilities"),
    execute: (id: string, params?: unknown) =>
      transport.call<ExecutionResult>("command.execute", { id, params }),
  };
}
