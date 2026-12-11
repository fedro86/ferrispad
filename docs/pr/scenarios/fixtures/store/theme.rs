/// A syntax theme: the editor's colours, light or dark.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SyntaxTheme {
    OceanDark,
    OceanLight,
    EightiesDark,
    MochaDark,
    SolarizedDark,
    SolarizedLight,
    InspiredGitHub,
}

impl SyntaxTheme {
    pub fn background(self) -> (u8, u8, u8) {
        match self {
            Self::OceanDark => (43, 48, 59),
            Self::OceanLight => (239, 241, 245),
            Self::EightiesDark => (45, 45, 45),
            Self::MochaDark => (59, 50, 40),
            Self::SolarizedDark => (0, 43, 54),
            Self::SolarizedLight => (253, 246, 227),
            Self::InspiredGitHub => (255, 255, 255),
        }
    }

    pub fn is_dark(self) -> bool {
        let (r, g, b) = self.background();
        (r as u32 + g as u32 + b as u32) < 384
    }
}
