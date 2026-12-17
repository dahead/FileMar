use gpui::Rgba;

/// A color with 8 bits per channel: what the dialog starts with and what it returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    pub const WHITE: Rgb8 = Rgb8::new(0xFF, 0xFF, 0xFF);
    pub const BLACK: Rgb8 = Rgb8::new(0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Six hex digits without `#`, upper case (`5780FF`).
    pub fn to_hex(self) -> String {
        format!("{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Six hex digits, with or without a leading `#`.
    pub fn parse_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#').unwrap_or(text);
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |index: usize| u8::from_str_radix(digits.get(index..index + 2)?, 16).ok();
        Some(Rgb8::new(byte(0)?, byte(2)?, byte(4)?))
    }

    /// The nearest color to `color` (its alpha left out).
    pub fn from_rgba(color: Rgba) -> Self {
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        Rgb8::new(channel(color.r), channel(color.g), channel(color.b))
    }

    pub fn to_rgba(self) -> Rgba {
        Rgba {
            r: f32::from(self.r) / 255.0,
            g: f32::from(self.g) / 255.0,
            b: f32::from(self.b) / 255.0,
            a: 1.0,
        }
    }

    /// The color in HSL; a gray has hue 0 and saturation 0.
    pub fn to_hsl(self) -> Hsl {
        let [red, green, blue] = [self.r, self.g, self.b].map(|channel| f32::from(channel) / 255.0);
        let max = red.max(green).max(blue);
        let min = red.min(green).min(blue);
        let lightness = (max + min) / 2.0;
        let chroma = max - min;
        if chroma <= f32::EPSILON {
            return Hsl {
                hue: 0.0,
                saturation: 0.0,
                lightness,
            };
        }
        let saturation = chroma / (1.0 - (2.0 * lightness - 1.0).abs());
        let sector = if max == red {
            ((green - blue) / chroma).rem_euclid(6.0)
        } else if max == green {
            (blue - red) / chroma + 2.0
        } else {
            (red - green) / chroma + 4.0
        };
        Hsl {
            hue: sector * 60.0,
            saturation: saturation.clamp(0.0, 1.0),
            lightness,
        }
    }
}

/// Hue in degrees (0 up to 360), saturation and lightness from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsl {
    pub hue: f32,
    pub saturation: f32,
    pub lightness: f32,
}

impl Hsl {
    /// The same color with every part in its range.
    fn clamped(self) -> Self {
        Hsl {
            hue: self.hue.rem_euclid(360.0),
            saturation: self.saturation.clamp(0.0, 1.0),
            lightness: self.lightness.clamp(0.0, 1.0),
        }
    }

    pub fn to_rgb(self) -> Rgb8 {
        let Hsl {
            hue,
            saturation,
            lightness,
        } = self.clamped();
        let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
        let sector = hue / 60.0;
        let second = chroma * (1.0 - (sector.rem_euclid(2.0) - 1.0).abs());
        let (red, green, blue) = match sector as u32 {
            0 => (chroma, second, 0.0),
            1 => (second, chroma, 0.0),
            2 => (0.0, chroma, second),
            3 => (0.0, second, chroma),
            4 => (second, 0.0, chroma),
            _ => (chroma, 0.0, second),
        };
        let offset = lightness - chroma / 2.0;
        let byte = |value: f32| ((value + offset) * 255.0).round().clamp(0.0, 255.0) as u8;
        Rgb8::new(byte(red), byte(green), byte(blue))
    }
}

/// The color being chosen, as RGB and as HSL at once. HSL keeps what RGB cannot say: the hue of a gray and the
/// saturation of black and white, so the marks in the spectrum stay where the user put them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorState {
    rgb: Rgb8,
    hsl: Hsl,
}

impl ColorState {
    pub fn new(rgb: Rgb8) -> Self {
        Self {
            rgb,
            hsl: rgb.to_hsl(),
        }
    }

    pub fn rgb(&self) -> Rgb8 {
        self.rgb
    }

    pub fn hsl(&self) -> Hsl {
        self.hsl
    }

    pub fn set_rgb(&mut self, rgb: Rgb8) {
        let mut hsl = rgb.to_hsl();
        if hsl.saturation == 0.0 {
            hsl.hue = self.hsl.hue;
        }
        if hsl.lightness <= 0.0 || hsl.lightness >= 1.0 {
            hsl.saturation = self.hsl.saturation;
        }
        self.rgb = rgb;
        self.hsl = hsl;
    }

    pub fn set_hsl(&mut self, hsl: Hsl) {
        self.hsl = hsl.clamped();
        self.rgb = self.hsl.to_rgb();
    }
}

/// One number field of the custom page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    Hue,
    Saturation,
    Lightness,
    Red,
    Green,
    Blue,
}

impl Channel {
    /// Every channel in the order of the fields: the HSL column, then the RGB column.
    pub const ALL: [Channel; 6] = [
        Channel::Hue,
        Channel::Saturation,
        Channel::Lightness,
        Channel::Red,
        Channel::Green,
        Channel::Blue,
    ];

    /// The largest value of the field (the smallest is 0): degrees, percent or the byte.
    pub fn max(self) -> u16 {
        match self {
            Channel::Hue => 359,
            Channel::Saturation | Channel::Lightness => 100,
            Channel::Red | Channel::Green | Channel::Blue => 255,
        }
    }

    pub fn get(self, state: &ColorState) -> u16 {
        let percent = |fraction: f32| (fraction * 100.0).round() as u16;
        let hsl = state.hsl();
        let rgb = state.rgb();
        match self {
            Channel::Hue => (hsl.hue.round() as u16) % 360,
            Channel::Saturation => percent(hsl.saturation),
            Channel::Lightness => percent(hsl.lightness),
            Channel::Red => u16::from(rgb.r),
            Channel::Green => u16::from(rgb.g),
            Channel::Blue => u16::from(rgb.b),
        }
    }

    /// Sets the field to `value`, held to its range.
    pub fn set(self, state: &mut ColorState, value: u16) {
        let value = value.min(self.max());
        let byte = value as u8;
        let fraction = f32::from(value) / 100.0;
        let mut hsl = state.hsl();
        let mut rgb = state.rgb();
        match self {
            Channel::Hue => hsl.hue = f32::from(value),
            Channel::Saturation => hsl.saturation = fraction,
            Channel::Lightness => hsl.lightness = fraction,
            Channel::Red => rgb.r = byte,
            Channel::Green => rgb.g = byte,
            Channel::Blue => rgb.b = byte,
        }
        match self {
            Channel::Hue | Channel::Saturation | Channel::Lightness => state.set_hsl(hsl),
            Channel::Red | Channel::Green | Channel::Blue => state.set_rgb(rgb),
        }
    }

    /// The field moved by `steps` (negative: down), held to its range; the hue wraps around.
    pub fn step(self, state: &mut ColorState, steps: i32) {
        let max = i32::from(self.max());
        let moved = i32::from(self.get(state)) + steps;
        let value = match self {
            Channel::Hue => moved.rem_euclid(max + 1),
            _ => moved.clamp(0, max),
        };
        self.set(state, value as u16);
    }

    /// How many digits the field takes.
    pub fn digits(self) -> usize {
        self.max().to_string().len()
    }
}
