//! Spike (docs/spikes/rune-kit-widgets.md): rune-kit's switch, segmented control and button,
//! skinned to the Act 4 look `widgets.rs` draws by hand. The skin is data: our [`Palette`] fills a
//! [`Kit`]'s tokens (colours, radius, type, elevation) and its `metrics` (sizes, focus ring); the
//! widgets themselves are the kit's.

use crate::theme::{Palette, font};
use rune::{Color, El, Shadow, Tx};
use rune_kit::{
    Button, ButtonMetrics, ButtonSkin, ButtonVariant, BySize, ControlSize, FocusRingMetrics, Kit, Metrics,
    SegmentedControl, SegmentedMetrics, Switch, SwitchLook, SwitchMetrics,
};

fn black(a: f32) -> Color {
    Color { r: 0.0, g: 0.0, b: 0.0, a }
}

fn all<T: Copy>(v: T) -> BySize<T> {
    BySize { mini: v, small: v, regular: v, large: v, extra_large: v }
}

/// The kit, dressed as discobox-ui: `Palette` roles in, kit tokens out.
pub fn kit(p: &Palette) -> Kit {
    let mut k = Kit::neutral(p.dark);
    {
        let c = &mut k.c;
        c.page = p.canvas;
        // Segmented: groove (`hover`), raised pill (`canvas`) with a faint ring, no groove ring.
        c.layer_01 = p.hover;
        c.bg_base = p.canvas;
        c.border_base = Color::TRANSPARENT;
        c.border_strong = black(0.07);
        // Switch: accent when on, a quiet grey when off, white knobs in both themes.
        c.bg_accent = p.accent;
        c.layer_04 = p.text_tertiary.alpha(0.35);
        c.knob = Color::WHITE;
        c.knob_on = Color::WHITE;
        // Text, hover, press and the focus ring.
        c.text_base = p.text;
        c.text_muted = p.text_secondary;
        c.text_faint = p.text_tertiary;
        c.hover = p.hover;
        c.pressed = p.selection;
        c.border_focus = p.accent;
    }
    // The knob's small shadow (`widgets::switch`); no track shadows.
    k.elevation.elements = vec![Shadow { y: 1.0, blur: 1.0, color: black(0.2), ..Shadow::default() }];
    k.elevation.switch_on = Vec::new();
    k.elevation.switch_off = Vec::new();
    k.radius.sm = 4.0;
    k.radius.md = 6.0;
    k.ty.ui = font::CAPTION; // segmented labels
    k.ty.ui_medium = font::CALLOUT_MEDIUM; // button labels
    let mut look = SwitchLook::flat(&k);
    look.track_border = 0.0;
    // `Metrics` has private fields, so it is set field by field, not built with `..default()`.
    let m: &mut Metrics = &mut k.metrics;
    m.switch = Some(all(SwitchMetrics {
        track_width: 30.0,
        track_height: 18.0,
        knob_width: 14.0,
        knob_height: 14.0,
        inset: 2.0,
    }));
    m.switch_look = Some(look);
    m.segmented = Some(SegmentedMetrics { height: 22.0, padding_x: 8.0, radius: 6.0, inset: 2.0, gap: 2.0 });
    m.button = Some(all(ButtonMetrics { height: 24.0, padding_x: 10.0, radius: 6.0, icon: 14.0 }));
    m.focus_ring = Some(FocusRingMetrics { width: 2.0, offset: 2.0 });
    k
}

thread_local! {
    // `Palette::new` is a pure function of the theme, so a kit per theme is built once.
    static KITS: [Kit; 2] = [kit(&Palette::new(false)), kit(&Palette::new(true))];
}

fn with_kit<R>(dark: bool, f: impl FnOnce(&Kit) -> R) -> R {
    KITS.with(|k| f(&k[usize::from(dark)]))
}

/// `widgets::switch`, the kit's. The caller adds a press handler (or none).
pub fn switch(key: &str, on: bool, enabled: bool, dark: bool) -> El {
    with_kit(dark, |k| Switch::new(on).hide_label().disabled(!enabled).build(k)).key(key)
}

/// `widgets::segmented_with`, the kit's: `pick` gets the index of the segment pressed.
pub fn segmented<S: 'static>(
    key: &str,
    titles: &[&str],
    selected: Option<usize>,
    dark: bool,
    pick: impl Fn(&mut S, usize, &mut Tx) + Clone + 'static,
) -> El {
    with_kit(dark, |k| SegmentedControl::new(titles, selected).width(None).on_pick(pick).build(k)).key(key)
}

/// The bordered push button (`widgets::button`, not prominent), the kit's `Neutral` variant
/// skinned: `surface` fill, 1 pt `border` ring, `hover` wash, `text` label.
pub fn button<S: 'static>(
    key: &str,
    title: &str,
    disabled: bool,
    help: Option<&str>,
    dark: bool,
    on_press: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let p = Palette::new(dark);
    with_kit(dark, |k| {
        let skin = ButtonSkin::for_variant(k, ButtonVariant::Neutral)
            .fill(p.surface)
            .shadows(Vec::new())
            .ring(Some((1.0, p.border)))
            .ink(p.text)
            .disabled_opacity(0.5);
        let mut b =
            Button::new(title).control_size(ControlSize::Regular).skin(skin).disabled(disabled).on_press(on_press);
        if let Some(h) = help {
            b = b.help(h);
        }
        b.build(k)
    })
    .key(key)
}
