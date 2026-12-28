use gpui::{Hsla, Window, WindowAppearance, rgb};

#[derive(Clone, Copy)]
pub struct Colors {
    pub canvas: Hsla,
    pub panel: Hsla,
    pub cap: Hsla,
    pub rule: Hsla,
    pub good: Hsla,
    pub key: Hsla,
    pub key_ink: Hsla,
    pub quote: Hsla,
    pub paper: Hsla,
    pub rail: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub edge: Hsla,
    pub selected: Hsla,
    pub accent: Hsla,
    pub warning: Hsla,
}

impl Colors {
    pub fn new(window: &Window) -> Self {
        let dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let color = |light, dark_color| rgb(if dark { dark_color } else { light }).into();
        Self {
            canvas: color(0xf3f4f5, 0x101113),
            paper: color(0xffffff, 0x17191b),
            rail: color(0xf1f2f3, 0x1c1e20),
            panel: color(0xeaedef, 0x212326),
            cap: color(0xe4e6e8, 0x25282a),
            ink: color(0x17191b, 0xf2f2ef),
            muted: color(0x525960, 0xadb4ba),
            edge: color(0xd1d6da, 0x383c3e),
            rule: color(0x8c9298, 0x585e64),
            selected: color(0xffedc9, 0x392f1e),
            accent: color(0x874a00, 0xfec04c),
            good: color(0x18613c, 0xa8ddbf),
            quote: color(0x754818, 0xf0d7a2),
            warning: color(0x982624, 0xff9990),
            key: rgb(0xffbf48).into(),
            key_ink: rgb(0x1d180e).into(),
        }
    }
}
