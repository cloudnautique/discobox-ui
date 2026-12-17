//! Interface icons as SVG bodies (Lucide, ISC licence), drawn in the element's text colour.

use rune::Icon;

macro_rules! lucide {
    ($name:ident, $id:literal, $body:literal) => {
        pub static $name: Icon = Icon::svg(
            $id,
            concat!(
                r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</svg>"
            ),
        );
    };
}

lucide!(CHEVRON_DOWN, "chevron-down", r#"<path d="m6 9 6 6 6-6"/>"#);
lucide!(CHEVRON_RIGHT, "chevron-right", r#"<path d="m9 18 6-6-6-6"/>"#);
lucide!(SEARCH, "search", r#"<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>"#);
lucide!(
    MONITOR,
    "monitor",
    r#"<rect width="20" height="14" x="2" y="3" rx="2"/><path d="M8 21h8"/><path d="M12 17v4"/>"#
);
lucide!(
    LAYERS,
    "layers",
    r#"<path d="m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"/><path d="m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"/><path d="m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"/>"#
);
lucide!(
    FOLDER,
    "folder",
    r#"<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>"#
);
lucide!(
    KEY,
    "key",
    r#"<path d="M15.5 12a5 5 0 1 0-3.5-8.5 5 5 0 0 0 0 7L2 20v2h4v-3h3v-3l3.5-3.5a5 5 0 0 0 3 .5Z"/><path d="M16 7h.01"/>"#
);
lucide!(CLOCK, "clock", r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>"#);
lucide!(TERMINAL, "terminal", r#"<polyline points="4 17 10 11 4 5"/><line x1="12" x2="20" y1="19" y2="19"/>"#);
lucide!(
    REFRESH,
    "refresh",
    r#"<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>"#
);
lucide!(PLUS, "plus", r#"<path d="M5 12h14"/><path d="M12 5v14"/>"#);
lucide!(PLAY, "play", r#"<polygon points="6 3 20 12 6 21 6 3"/>"#);
lucide!(SQUARE, "square", r#"<rect width="14" height="14" x="5" y="5" rx="2"/>"#);
lucide!(
    ARCHIVE,
    "archive",
    r#"<rect width="20" height="5" x="2" y="3" rx="1"/><path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8"/><path d="M10 12h4"/>"#
);
lucide!(SIDEBAR, "sidebar", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>"#);
lucide!(
    ALERT,
    "alert",
    r#"<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>"#
);
// Act 6's glyphs (the handoff's `icons/`): the message box's send and stop, and a question.
lucide!(SEND, "send", r#"<path d="M12 19V5M6 11l6-6 6 6"/>"#);
lucide!(STOP, "stop", r#"<rect x="7" y="7" width="10" height="10" rx="2" fill="currentColor"/>"#);
lucide!(
    QUESTION,
    "question",
    r#"<circle cx="12" cy="12" r="8.5"/><path d="M9.7 9.6c.2-1.3 1.1-2 2.4-2s2.3.8 2.3 2c0 1.6-2.3 1.8-2.3 3.4M12 16.3v.1"/>"#
);
lucide!(UPGRADE, "upgrade", r#"<circle cx="12" cy="12" r="9"/><path d="M12 16V8m-4 4 4-4 4 4"/>"#);
lucide!(
    REPAIR,
    "repair",
    r#"<path d="m4 3 4 1 1 3-2 2-3-1-1-4 3 2 1-1-2-3m4 6 11 11-2 2L7 10m6-1 3-3 1-2 4-2 1 1-2 4-2 1-3 3m-4 4-5 5a2 2 0 0 1-3-3l5-5"/>"#
);
lucide!(
    REPAIR_FILLED,
    "repair-filled",
    r#"<path fill="currentColor" d="m4 3 4 1 1 3-2 2-3-1-1-4 3 2 1-1-2-3m4 6 11 11-2 2L7 10Z"/><path fill="currentColor" d="m13 9 3-3 1-2 4-2 1 1-2 4-2 1-3 3Zm-2 6-5 5a2 2 0 0 1-3-3l5-5Z"/>"#
);
lucide!(X, "x", r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#);
lucide!(
    ELLIPSIS,
    "ellipsis",
    r#"<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>"#
);
lucide!(CHECK, "check", r#"<path d="M20 6 9 17l-5-5"/>"#);
lucide!(
    TAG,
    "tag",
    r#"<path d="M12.59 2.59A2 2 0 0 0 11.17 2H4a2 2 0 0 0-2 2v7.17a2 2 0 0 0 .59 1.42l8.7 8.7a2.43 2.43 0 0 0 3.42 0l6.58-6.58a2.43 2.43 0 0 0 0-3.42Z"/><circle cx="7.5" cy="7.5" r=".5" fill="currentColor"/>"#
);
lucide!(FILTER, "filter", r#"<path d="M3 6h18"/><path d="M7 12h10"/><path d="M10 18h4"/>"#);
lucide!(CIRCLE, "circle", r#"<circle cx="12" cy="12" r="9"/>"#);
lucide!(
    BRANCH,
    "branch",
    r#"<line x1="6" x2="6" y1="3" y2="15"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/>"#
);
lucide!(
    GLOBE,
    "globe",
    r#"<circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/>"#
);
lucide!(
    PALETTE,
    "palette",
    r#"<circle cx="13.5" cy="6.5" r=".5" fill="currentColor"/><circle cx="17.5" cy="10.5" r=".5" fill="currentColor"/><circle cx="8.5" cy="7.5" r=".5" fill="currentColor"/><circle cx="6.5" cy="12.5" r=".5" fill="currentColor"/><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.926 0 1.648-.746 1.648-1.688 0-.437-.18-.835-.437-1.125-.29-.289-.438-.652-.438-1.125a1.64 1.64 0 0 1 1.668-1.668h1.996c3.051 0 5.555-2.503 5.555-5.554C21.965 6.012 17.461 2 12 2z"/>"#
);
lucide!(
    BELL,
    "bell",
    r#"<path d="M10.268 21a2 2 0 0 0 3.464 0"/><path d="M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326"/>"#
);
lucide!(
    ACTIVITY,
    "activity",
    r#"<path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"/>"#
);
lucide!(
    KEYBOARD,
    "keyboard",
    r#"<path d="M10 8h.01"/><path d="M12 12h.01"/><path d="M14 8h.01"/><path d="M16 12h.01"/><path d="M18 8h.01"/><path d="M6 8h.01"/><path d="M7 16h10"/><path d="M8 12h.01"/><rect width="20" height="16" x="2" y="4" rx="2"/>"#
);
lucide!(
    NETWORK,
    "network",
    r#"<rect x="16" y="16" width="6" height="6" rx="1"/><rect x="2" y="16" width="6" height="6" rx="1"/><rect x="9" y="2" width="6" height="6" rx="1"/><path d="M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3"/><path d="M12 12V8"/>"#
);
lucide!(
    SETTINGS,
    "settings",
    r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#
);
lucide!(CHECK_CIRCLE, "circle-check", r#"<circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/>"#);
lucide!(
    PAUSE_CIRCLE,
    "pause-circle",
    r#"<circle cx="12" cy="12" r="10"/><line x1="10" x2="10" y1="15" y2="9"/><line x1="14" x2="14" y1="15" y2="9"/>"#
);
lucide!(
    PACKAGE,
    "package",
    r#"<path d="M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z"/><path d="M12 22V12"/><path d="m3.3 7 7.703 4.734a2 2 0 0 0 2.004 0L20.7 7"/><path d="m7.5 4.27 9 5.15"/>"#
);

lucide!(
    MAXIMIZE,
    "maximize",
    r#"<path d="M8 3H5a2 2 0 0 0-2 2v3m13-5h3a2 2 0 0 1 2 2v3M3 16v3a2 2 0 0 0 2 2h3m13-5v3a2 2 0 0 1-2 2h-3"/>"#
);
lucide!(
    MINIMIZE,
    "minimize",
    r#"<path d="M8 3v3a2 2 0 0 1-2 2H3m13-5v3a2 2 0 0 0 2 2h3M8 21v-3a2 2 0 0 0-2-2H3m13 5v-3a2 2 0 0 1 2-2h3"/>"#
);

lucide!(
    COPY,
    "copy",
    r#"<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#
);
lucide!(
    FILE,
    "file",
    r#"<path d="M6 22h12a2 2 0 0 0 2-2V8l-6-6H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2Z"/><path d="M14 2v6h6"/>"#
);

/// The Act 4 line set (`docs/design/act4/icons/`): a 24-unit grid, 1.7 stroke, round caps and
/// joins, drawn at 14 to 18. The scripts name them as `home`, `inbox`, `sparkles`, `gear`,
/// `search`, `file`, `services`, `issue`, `doc`, `clock`, `computer`, `panel`, `code` and `tasks`.
pub mod line {
    use rune::Icon;

    macro_rules! line {
        ($name:ident, $id:literal, $body:literal) => {
            pub static $name: Icon = Icon::svg(
                concat!("line-", $id),
                concat!(
                    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">"#,
                    $body,
                    "</svg>"
                ),
            );
        };
    }

    line!(HOME, "home", r#"<path d="M3 10.5 12 3l9 7.5"/><path d="M5 9.5V20h14V9.5"/>"#);
    line!(INBOX, "inbox", r#"<path d="M3 13h5l1.5 3h5L16 13h5"/><path d="M5 5h14l2 8v6H3v-6z"/>"#);
    line!(
        SPARKLES,
        "sparkles",
        r#"<path d="M12 3v4M12 17v4M3 12h4M17 12h4M6 6l2.5 2.5M15.5 15.5 18 18M6 18l2.5-2.5M15.5 8.5 18 6"/>"#
    );
    line!(
        GEAR,
        "gear",
        r#"<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9 7 7M17 17l2.1 2.1M4.9 19.1 7 17M17 7l2.1-2.1"/>"#
    );
    line!(SEARCH, "search", r#"<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4.5 4.5"/>"#);
    line!(FILE, "file", r#"<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>"#);
    line!(
        SERVICES,
        "services",
        r#"<rect x="3.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.5"/>"#
    );
    line!(ISSUE, "issue", r#"<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="1.5"/>"#);
    line!(DOC, "doc", r#"<path d="M6 3h12v18H6z"/><path d="M9 8h6M9 12h6M9 16h4"/>"#);
    line!(CLOCK, "clock", r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>"#);
    line!(COMPUTER, "computer", r#"<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M9 20h6M12 16v4"/>"#);
    line!(PANEL, "panel", r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M15 4v16"/>"#);
    line!(CODE, "code", r#"<path d="M8 7l-5 5 5 5"/><path d="M16 7l5 5-5 5"/><path d="M13.5 5l-3 14"/>"#);
    // Act 6 (`icons/tasks.svg` of its handoff): the sidebar's Tasks.
    line!(TASKS, "tasks", r#"<path d="m3.5 6.5 1.8 1.8 3.2-3.4M3.5 16.5l1.8 1.8 3.2-3.4M12.5 6.5h8M12.5 16.5h8"/>"#);
}

/// The Act 5 agent glyphs (`docs/design/act5/icons/`): original drawings, not vendor logos, on a
/// 24-unit grid with a 2.2 stroke (heavier than the line set: they are drawn at 10 to 18). The
/// scripts name them `agent-claude`, `agent-codex`, `agent-opencode`, `agent-copilot` and
/// `agent-gemini`.
pub mod agent {
    use rune::Icon;

    macro_rules! glyph {
        ($name:ident, $id:literal, $body:literal) => {
            pub static $name: Icon = Icon::svg(
                concat!("agent-", $id),
                concat!(
                    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">"#,
                    $body,
                    "</svg>"
                ),
            );
        };
    }

    glyph!(CLAUDE, "claude", r#"<path d="M12 3v18M3 12h18M5.6 5.6l12.8 12.8M18.4 5.6 5.6 18.4"/>"#);
    glyph!(
        CODEX,
        "codex",
        r#"<path d="M12 2.6 20.2 7.3v9.4L12 21.4 3.8 16.7V7.3z"/><path d="m8.4 9.2 2.8 2.8-2.8 2.8M13 15h3"/>"#
    );
    glyph!(OPENCODE, "opencode", r#"<rect x="4.5" y="3" width="15" height="18" rx="2"/><path d="M9.5 8h5v8h-5z"/>"#);
    glyph!(
        COPILOT,
        "copilot",
        r#"<path d="M3.5 13c0-4.6 3.4-8 8.5-8s8.5 3.4 8.5 8v2.4c0 2.2-3.8 4.1-8.5 4.1s-8.5-1.9-8.5-4.1z"/><path d="M9 12.5v3M15 12.5v3"/>"#
    );
    glyph!(
        GEMINI,
        "gemini",
        r#"<path d="M12 2.5c.8 5.4 4.1 8.7 9.5 9.5-5.4.8-8.7 4.1-9.5 9.5-.8-5.4-4.1-8.7-9.5-9.5 5.4-.8 8.7-4.1 9.5-9.5z"/>"#
    );
}
