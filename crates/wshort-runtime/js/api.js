// Minimal plugin-facing API for M2.
//
// Types are documented with JSDoc so editors can provide completion without a
// TypeScript build step.

/**
 * @typedef {Object} RpcRequest
 * @property {string} method
 * @property {unknown} [params]
 */

/**
 * @typedef {Object} RpcError
 * @property {string} code
 * @property {string} message
 * @property {unknown} [data]
 */

/**
 * @typedef {Object} RpcResponse
 * @property {unknown} [result]
 * @property {RpcError} [error]
 */
//
// This module is evaluated during bootstrap. It captures the private ops before
// the bootstrap script removes `Deno` from the global object, so the closures
// remain usable after the raw bridge is gone.

/**
 * @typedef {Object} RuntimeOps
 * @property {(request: RpcRequest) => Promise<RpcResponse>} op_wshort_rpc
 * @property {(level: number, message: string) => void} op_wshort_log
 */

/** @type {RuntimeOps} */
const ops = Deno.core.ops;

function format(args) {
  return args
    .map((value) => {
      try {
        return typeof value === "string" ? value : JSON.stringify(value);
      } catch (_) {
        return String(value);
      }
    })
    .join(" ");
}

const consoleObject = Object.freeze({
  log: (...args) => ops.op_wshort_log(0, format(args)),
  info: (...args) => ops.op_wshort_log(0, format(args)),
  debug: (...args) => ops.op_wshort_log(0, format(args)),
  warn: (...args) => ops.op_wshort_log(1, format(args)),
  error: (...args) => ops.op_wshort_log(2, format(args)),
});

try {
  Object.defineProperty(globalThis, "console", {
    value: consoleObject,
    configurable: true,
    writable: false,
  });
} catch (_) {
  // A non-configurable host console is acceptable; the API still works.
}

if (typeof queueMicrotask === "undefined") {
  globalThis.queueMicrotask = (callback) => {
    Promise.resolve().then(() => callback());
  };
}

/**
 * Call a host method.
 *
 * @param {string} method Non-empty host method name.
 * @param {unknown} [params] JSON-serializable parameters.
 * @returns {Promise<unknown>} Host result.
 * @throws {TypeError} If method or params are invalid.
 * @throws {Error} If the host returns an error.
 */
async function invoke(method, params = {}) {
  if (typeof method !== "string" || method.length === 0) {
    throw new TypeError("wshort:api invoke() requires a non-empty method name");
  }

  const response = await ops.op_wshort_rpc({ method, params });
  if (response.error) {
    const error = new Error(response.error.message);
    error.code = response.error.code;
    if (response.error.data !== undefined) {
      error.data = response.error.data;
    }
    throw error;
  }

  return response.result;
}

const api = Object.freeze({ invoke });

export { invoke };
export default api;
