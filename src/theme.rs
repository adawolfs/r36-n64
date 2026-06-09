//! First-generation Pokédex color palette for the SDL R36S UI.

pub mod sdl {
    use sdl2::pixels::Color;

    #[derive(Clone, Copy)]
    pub struct Palette {
        pub shell_red: Color,
        pub deep_red: Color,
        pub shell_highlight: Color,
        pub shell_mid: Color,
        pub lens_blue: Color,
        pub lens_highlight: Color,
        pub light_red: Color,
        pub light_yellow: Color,
        pub light_green: Color,
        pub screen_bg: Color,
        pub screen_dim: Color,
        pub screen_fg: Color,
        pub screen_grid: Color,
        pub screen_edge: Color,
        pub screen_edge_dark: Color,
        pub shell_text: Color,
        pub shadow: Color,
    }

    pub const PALETTE: Palette = Palette {
        shell_red: Color::RGB(0xC8, 0x17, 0x2D),
        deep_red: Color::RGB(0x7E, 0x07, 0x13),
        shell_highlight: Color::RGB(0xF2, 0x55, 0x56),
        shell_mid: Color::RGB(0xA8, 0x0E, 0x20),
        lens_blue: Color::RGB(0x1E, 0x91, 0xFF),
        lens_highlight: Color::RGB(0xA8, 0xE2, 0xFF),
        light_red: Color::RGB(0xE4, 0x33, 0x34),
        light_yellow: Color::RGB(0xF8, 0xD7, 0x48),
        light_green: Color::RGB(0x38, 0xB6, 0x50),
        screen_bg: Color::RGB(0x0B, 0x31, 0x28),
        screen_dim: Color::RGB(0x1A, 0x63, 0x49),
        screen_fg: Color::RGB(0xD8, 0xF4, 0xC4),
        screen_grid: Color::RGB(0x12, 0x45, 0x37),
        screen_edge: Color::RGB(0xED, 0xE1, 0xBE),
        screen_edge_dark: Color::RGB(0xA9, 0x9B, 0x7D),
        shell_text: Color::RGB(0xFF, 0xF2, 0xEA),
        shadow: Color::RGB(0x34, 0x04, 0x09),
    };
}
