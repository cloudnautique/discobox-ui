// This app's `@app` module, registered by src/ui/psycho/host.rs (`options`, `setup`), and
// mapped to this file by tsconfig.json's `paths`.
import type { Action, SettingsAction } from "./model";

/**
 * Asks the app to do something: views call it through the typed senders in ./send.ts. Rust decodes
 * it into the window's own enum (`Action`, or `SettingsAction` in Settings) or throws a TypeError.
 */
export declare function dispatch(action: Action | SettingsAction): void;
