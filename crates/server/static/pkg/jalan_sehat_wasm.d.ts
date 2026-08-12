/* tslint:disable */
/* eslint-disable */

/**
 * Holds a decoded snapshot and answers lookups against it.
 */
export class LookupEngine {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Look up a called number. Returns the `LookupResult` as a JS value
     * (`"NotOurs"` or `{ Ours: { ticket, holder_name, already_won } }`) —
     * the exact shape the server's `/lookup` endpoint returns.
     */
    lookup(number: string): any;
    /**
     * Build from the snapshot JSON string (as returned by `/api/events/{id}/export`).
     *
     * Returns an error string if the JSON can't be parsed or the snapshot
     * version is newer than this build understands.
     */
    constructor(snapshot_json: string);
    /**
     * Event name, for showing which snapshot is loaded.
     */
    readonly event_name: string;
    /**
     * Number of tickets in the loaded snapshot.
     */
    readonly ticket_count: number;
}

/**
 * Normalize a single number the same way the whole system does. Exposed for
 * the PWA to preview/echo what will be matched.
 */
export function normalize_number(raw: string): string;

/**
 * Parse a free-form batch blob into a JSON array of raw number strings, or
 * return an error string. Lets the PWA validate paste input offline too.
 */
export function parse_batch_json(blob: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_lookupengine_free: (a: number, b: number) => void;
    readonly lookupengine_event_name: (a: number) => [number, number];
    readonly lookupengine_lookup: (a: number, b: number, c: number) => [number, number, number];
    readonly lookupengine_new: (a: number, b: number) => [number, number, number];
    readonly lookupengine_ticket_count: (a: number) => number;
    readonly normalize_number: (a: number, b: number) => [number, number];
    readonly parse_batch_json: (a: number, b: number) => [number, number, number, number];
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
