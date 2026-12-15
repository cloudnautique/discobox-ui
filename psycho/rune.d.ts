// Types for rune-psychoscript's `@rune/ui` (the subset these scripts use) and its JSX, plus this
// app's host nodes. Rune ships no declarations yet, so this file is hand-written from its README
// and `ui/props.rs`. `cargo test rune_types_match_the_engine` fails when a prop declared here is
// one the engine doesn't read, and when a host node's props differ from src/ui/psycho/mod.rs.
// The model and action types come from Rust (./model.ts, written by ts-rs).

declare module "@rune/ui" {
  /** A node `@rune/ui` built. Opaque: scripts only pass it on. */
  export type Node = { readonly __runeNode: true };
  export type Child = Node | string | number | false | null | undefined | Child[];

  /** Palette roles the app maps (src/ui/psycho/mod.rs, `color`), or `hex("#rrggbb")`. */
  export type Color =
    | "accent" | "canvas" | "chrome" | "sidebar" | "surface" | "border" | "selection" | "hover"
    | "text" | "text-secondary" | "text-tertiary" | "success" | "warning" | "danger"
    | "activity-attention" | "activity-failure" | "accent-hover" | "on-accent"
    | "badge-solid" | "terminal-bg" | "terminal-fg"
    | { readonly __runeHex: true };
  export type Size = number | "full" | `${number}%`;
  export type Role =
    | "none" | "group" | "region" | "button" | "link" | "switch" | "checkbox" | "radio" | "tab"
    | "tablist" | "list" | "listitem" | "heading" | "img" | "status" | "timer" | "alert" | "slider"
    | "spinbutton" | "textbox" | "progressbar" | "dialog" | "combobox" | "tooltip";
  export type Weight = "regular" | "medium" | "semibold" | "bold" | number;

  /** Distances from the parent's edges for `pin`; leave out an edge to let size decide. */
  export type Pin = { left?: number; top?: number; right?: number; bottom?: number };

  export interface UiEvent {
    kind: string;
    key?: string;
    shift?: boolean;
    alt?: boolean;
    mod?: boolean;
  }

  /** What `onDrag` receives: the pointer in the node's own points (`x`, `y`) and as fractions of its size (`fx`, `fy`), and its travel since the press (`dx`, `dy`, in window points). A cancelled drag ends with `phase: "up"` and `cancelled: true`. */
  export interface DragEvent {
    kind: "drag";
    phase: "down" | "move" | "up";
    x: number; y: number; fx: number; fy: number; dx: number; dy: number;
    cancelled: boolean;
    shift?: boolean; alt?: boolean; mod?: boolean;
  }

  export interface Props {
    key?: string;
    w?: Size; h?: Size; minW?: number; minH?: number; maxW?: number; maxH?: number;
    grow?: number;
    /** Whether the box may shrink below its content; the engine reads a boolean. */
    shrink?: boolean;
    pad?: number; px?: number; py?: number; pt?: number; pr?: number; pb?: number; pl?: number;
    /** Left margin. */
    ml?: number;
    gap?: number;
    align?: "start" | "center" | "end" | "stretch";
    justify?: "start" | "center" | "end" | "between";
    center?: boolean;
    wrap?: boolean;
    fill?: Color; hover?: Color; press?: Color;
    /** Colours painted over `fill`, 2 to 16, spaced evenly: `El::linear_gradient`, or `radial_gradient` with `radial`. There is no gradient border. */
    gradient?: Color[];
    /** The gradient's direction in degrees, as in CSS: 0 bottom to top, 90 left to right, 180 top to bottom, 135 toward the bottom right. */
    angle?: number;
    /** A radial gradient of this radius in points, centred at `cx`, `cy`. */
    radial?: number; cx?: number; cy?: number;
    border?: Color; borderWidth?: number; radius?: number;
    clip?: boolean;
    /** Positions the node against its parent's edges, out of the layout flow. */
    pin?: Pin;
    scrollY?: boolean; scrollX?: boolean;
    opacity?: number;
    /** An elevation name: `card`, `control`, `badge-glow` or `disco-glow` (`Palette::shadow`). */
    shadow?: "card" | "control" | "badge-glow" | "disco-glow";
    role?: Role; label?: string; help?: string; selected?: boolean; focusable?: boolean; disabled?: boolean;
    /** The side the `help` tooltip opens on (default below). */
    helpSide?: "top" | "left" | "right";
    /** Shows the `help` tooltip without a hover, for a screenshot or a tour. */
    helpOpen?: boolean;
    /** The axis a touch drag starts on: the other one scrolls. */
    dragAxis?: "x" | "y";
    cursor?: "default" | "pointer" | "text" | "not-allowed" | "grab";
    menuTrigger?: boolean;
    onPress?: (event: UiEvent) => void;
    onHover?: (event: UiEvent) => void;
    /** Down, then moves, then up. Tracks the pointer without Rust: a panel's grip, a resize handle. */
    onDrag?: (event: DragEvent) => void;
  }

  export interface TextProps extends Props {
    size?: number; weight?: Weight; color?: Color; mono?: boolean; tabular?: boolean;
    /** Break onto as many lines as the width needs (`El::wrap`). */
    wrap?: boolean;
    noWrap?: boolean; truncate?: boolean; maxLines?: number; selectable?: boolean;
    textAlign?: "start" | "center" | "end";
    /** Letter-spacing in points added after each glyph (negative tightens): `-0.025em` of 30 pt is `-0.75`. */
    tracking?: number;
  }

  /** One styled run of `<rich>` text. A plain string or number is a run in the node's own style. */
  export type RichRun =
    | string | number | null | undefined | false
    | { text: string; color?: Color; weight?: Weight; bold?: boolean; italic?: boolean; mono?: boolean; size?: number; underline?: boolean | Color; strike?: boolean; href?: string };

  /** `ui.virtualList`: lays out only the rows in view (`El::virtual_rows`), measuring each. */
  export interface VirtualListProps extends Props {
    count: number;
    estimatedRowHeight: number;
    /** Rows are rebuilt when this changes. */
    version?: number | string;
    renderRow: (index: number) => Node;
    rowKey?: (index: number) => string;
    rowVersions?: number[];
  }

  export function row(props?: Props | null, children?: Child[]): Node;
  export function col(props?: Props | null, children?: Child[]): Node;
  export function box(props?: Props | null, children?: Child[]): Node;
  export function spacer(props?: Props): Node;
  export function text(content: string, props?: TextProps, overlay?: TextProps): Node;
  /** Inline rich text: one wrapping paragraph of runs in different weights, colours or links (`ui.rich`). */
  export function rich(runs: RichRun[], props?: TextProps): Node;
  export function hex(color: string): Color;

  // This app's host nodes (src/ui/psycho/mod.rs, `options`).

  /** Icon names the `icon` host node knows (src/ui/psycho/mod.rs, `icon`). */
  export type IconName = "x" | "copy" | "refresh" | "monitor" | "network" | "globe" | "chevron-down" | "chevron-right" | "alert"
    | "terminal" | "tag" | "circle" | "folder" | "repair" | "repair-filled" | "upgrade" | "branch"
    | "ellipsis" | "layers" | "pause-circle" | "play" | "plus" | "palette" | "bell" | "activity"
    | "keyboard" | "key" | "check-circle" | "check" | "package"
    | "home" | "inbox" | "sparkles" | "gear" | "search" | "file" | "services" | "issue" | "doc" | "clock"
    | "computer" | "panel";
  /** The app's text styles (`theme::font`) the `wrapAnywhere` host node takes. */
  export type FontName = "caption" | "callout" | "callout-medium" | "body" | "headline" | "mono-caption";

  export interface IconProps { key?: string; size?: number; color?: Color }
  export interface SpinnerProps { key?: string; size?: number }
  export interface WrapAnywhereProps { key?: string; font?: FontName; color?: Color; selectable?: boolean }
  export interface UsageResizeProps { key?: string }
  export interface PanelGripProps { key?: string }
  export interface StatusLightProps {
    key?: string;
    light: import("./model").Light;
    working?: boolean;
    /** Turn the working arc; off when the window is hidden or motion is reduced. */
    animate?: boolean;
  }
  export interface SemanticsProps {
    key?: string;
    role?: "option" | "treeitem";
    checked?: boolean;
    expanded?: boolean;
  }
  export interface ContextMenuProps {
    key?: string;
    /** `box` and `lead` need `host` and `box`; `connection` (Settings ▸ Connections) needs `computer`. */
    menu: "box" | "lead" | "connection";
    host?: string;
    box?: string;
    computer?: string;
  }
  export interface SegmentedProps {
    key?: string;
    /** The bar's key; segment `i` is keyed `<name>-<i>`. */
    name: string;
    options: string[];
    /** The chosen option's index, or -1 for none. */
    selected: number;
    grow?: number;
    /** A fixed width for the whole bar. */
    w?: number;
    onPick: (event: { index: number }) => void;
  }
  export interface KitButtonProps {
    key?: string;
    /** The button's key. */
    name: string;
    title: string;
    disabled?: boolean;
    help?: string;
    opacity?: number;
    onPress: () => void;
  }
  export interface SlotProps {
    key?: string;
    /** The element's name, as Rust passed it for this render. */
    name: string;
  }
  export interface SwitchProps {
    key?: string;
    /** The switch's key. */
    name: string;
    on: boolean;
    /** Dimmed and not pressable when false. */
    enabled?: boolean;
    label: string;
    /** Out of the focus order, for a row that presses on the switch's behalf. */
    focusable?: boolean;
    /** Left out, the switch is only drawn. */
    onToggle?: () => void;
  }
}

declare namespace JSX {
  type Element = import("@rune/ui").Node;
  type Children = import("@rune/ui").Child | import("@rune/ui").Child[];
  interface ElementChildrenAttribute { children: {} }
  interface IntrinsicElements {
    row: import("@rune/ui").Props & { children?: Children };
    col: import("@rune/ui").Props & { children?: Children };
    box: import("@rune/ui").Props & { children?: Children };
    spacer: import("@rune/ui").Props;
    virtualList: import("@rune/ui").VirtualListProps;
    text: import("@rune/ui").TextProps & { children?: string | number | (string | number)[] };
    /** Runs in different weights or colours in one paragraph. */
    rich: import("@rune/ui").TextProps & { children?: import("@rune/ui").RichRun | import("@rune/ui").RichRun[] };
    // Host nodes.
    icon: import("@rune/ui").IconProps & { children: import("@rune/ui").IconName };
    spinner: import("@rune/ui").SpinnerProps;
    /** Text that may break inside a word (addresses, errors): `El::wrap_anywhere`. */
    wrapAnywhere: import("@rune/ui").WrapAnywhereProps & { children: string };
    /** The usage shelf's resize handle (a drag, kept in Rust). */
    usageResize: import("@rune/ui").UsageResizeProps;
    panelGrip: import("@rune/ui").PanelGripProps;
    /** One choice of a few, as a radio group (`widgets::segmented`). */
    segmented: import("@rune/ui").SegmentedProps;
    /** The bordered push button: rune-kit's `Button`, skinned (`kit_skin.rs`). */
    kitButton: import("@rune/ui").KitButtonProps;
    /** An on/off switch (`widgets::switch`). */
    switch: import("@rune/ui").SwitchProps;
    /** An element Rust built for this render, such as a text field bound to the window's state. */
    slot: import("@rune/ui").SlotProps;
    /** A box's status light (`widgets::status_light`). */
    statusLight: import("@rune/ui").StatusLightProps;
    /** Sets the `option` role, `checked` or `expanded` on its one child. */
    semantics: import("@rune/ui").SemanticsProps & { children: import("@rune/ui").Node };
    /** Opens a Rust menu (the box menu) on a secondary press of its one child. */
    contextMenu: import("@rune/ui").ContextMenuProps & { children: import("@rune/ui").Node };
  }
  interface IntrinsicAttributes { key?: string }
}
