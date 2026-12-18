declare namespace wasm_bindgen {
    /* tslint:disable */
    /* eslint-disable */

    /**
     * 新增条目（传入条目 JSON），返回新的加密 vault JSON 供 JS 持久化。
     */
    export function addEntry(entry_json: string): string;

    /**
     * 修改主密码：换盐重新派生密钥，返回新的加密 vault JSON。
     */
    export function changeMaster(old_master: string, new_master: string): string;

    /**
     * 创建新密码库。返回加密后的 vault JSON 字符串（交给 JS 存 localStorage）。
     */
    export function createVault(master: string): string;

    /**
     * 导出当前加密库文件（密文），交给 JS 存成文件，用主密码可在另一台设备打开。
     */
    export function exportVault(): string;

    /**
     * 生成强密码。
     */
    export function generatePassword(length: number, upper: boolean, lower: boolean, digits: boolean, symbols: boolean): string;

    /**
     * 从浏览器导出的 CSV 文本导入条目。
     * 返回 JSON：{ added: number, skipped: number, errors: string[] }，并持久化到 session。
     */
    export function importCsv(csv_text: string): string;

    /**
     * 是否已解锁（有活动会话）。
     */
    export function isUnlocked(): boolean;

    /**
     * 返回当前条目列表 JSON。
     */
    export function listEntries(): string;

    /**
     * 锁定：清除 wasm 内存中的密钥与明文。
     */
    export function lockVault(): void;

    /**
     * 用主密码解密另一台设备导出的加密库，把条目合并进当前会话。
     * 返回 "新的加密库 JSON\u{1}{ added, updated, skipped }"。
     * 合并规则：同 id 取 updated_at 更新的一方；同「用户名+密码」视为同一条，避免重复。
     */
    export function mergeVault(master: string, vault_json: string): string;

    /**
     * 估算密码强度（0-4）。
     */
    export function passwordStrength(pw: string): number;

    /**
     * 删除条目，返回新的加密 vault JSON。
     */
    export function removeEntry(id: string): string;

    /**
     * 用主密码解锁。返回条目列表的 JSON 字符串。
     */
    export function unlockVault(master: string, vault_json: string): string;

    /**
     * 更新条目，返回新的加密 vault JSON。
     */
    export function updateEntry(entry_json: string): string;

}
declare type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

declare interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly addEntry: (a: number, b: number) => [number, number, number, number];
    readonly changeMaster: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly createVault: (a: number, b: number) => [number, number, number, number];
    readonly exportVault: () => [number, number, number, number];
    readonly generatePassword: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly importCsv: (a: number, b: number) => [number, number, number, number];
    readonly isUnlocked: () => number;
    readonly listEntries: () => [number, number, number, number];
    readonly lockVault: () => void;
    readonly mergeVault: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly passwordStrength: (a: number, b: number) => number;
    readonly removeEntry: (a: number, b: number) => [number, number, number, number];
    readonly unlockVault: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly updateEntry: (a: number, b: number) => [number, number, number, number];
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

declare type SyncInitInput = BufferSource | WebAssembly.Module;

declare namespace wasm_bindgen {
    /**
     * Instantiates the given `module`, which can either be bytes or
     * a precompiled `WebAssembly.Module`.
     *
     * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
     *
     * @returns {InitOutput}
     */
    export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;
}

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
declare function wasm_bindgen (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
