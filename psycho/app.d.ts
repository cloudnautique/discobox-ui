// This app's `@app` module, registered by src/ui/psycho/mod.rs (`options`, `setup`), and
// mapped to this file by tsconfig.json's `paths`.
import type { Action } from "./model";

/** Asks the app to do something. Rust decodes it into its `Action` enum or throws a TypeError. */
export declare function dispatch(action: Action): void;
