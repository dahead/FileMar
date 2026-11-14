//! The images of one icon a plugin registered: several sizes, and images for dark themes. What draws the icon
//! picks the image that fits the size it draws at and the theme.

use super::Icon;
use std::sync::Arc;

/// One icon's images, each with whether it is for dark themes. Never empty.
#[derive(Clone, Debug, PartialEq)]
pub struct IconSet(Arc<[(Icon, bool)]>);

impl IconSet {
    /// An icon with one image.
    pub fn one(icon: Icon, dark: bool) -> IconSet {
        IconSet(Arc::from(vec![(icon, dark)]))
    }

    /// The icon with `icon` added; an image of the same size and theme is replaced.
    pub fn with(&self, icon: Icon, dark: bool) -> IconSet {
        let same = |(known, d): &(Icon, bool)| *d == dark && (known.width, known.height) == (icon.width, icon.height);
        let mut images: Vec<(Icon, bool)> = self.0.iter().filter(|i| !same(i)).cloned().collect();
        images.push((icon, dark));
        IconSet(images.into())
    }

    /// The image to draw at `px` pixels in a light or dark theme: of the images for the theme (the ones for light
    /// themes where it has none for dark ones) the smallest that is at least `px` large, else the largest.
    pub fn pick(&self, px: u32, dark: bool) -> &Icon {
        let themed = dark && self.0.iter().any(|(_, d)| *d);
        let images = || self.0.iter().filter(move |(_, d)| *d == themed).map(|(icon, _)| icon);
        let side = |icon: &&Icon| icon.width.max(icon.height);
        let fits = images().filter(|icon| side(icon) >= px).min_by_key(side);
        fits.or_else(|| images().max_by_key(side)).unwrap_or(&self.0[0].0)
    }

    /// [`IconSet::pick`] for an icon drawn at `points` on a display scaled by `scale`.
    pub fn at(&self, points: f32, scale: f32, dark: bool) -> Icon {
        self.pick((points * scale).round() as u32, dark).clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(px: u32) -> Icon {
        super::super::icon_from_rgba(px, px, vec![0; (px * px * 4) as usize]).unwrap()
    }

    #[test]
    fn the_smallest_image_that_is_large_enough_is_drawn_and_dark_themes_get_their_own() {
        let set = IconSet::one(image(16), false).with(image(48), false).with(image(32), false);
        assert_eq!([8, 16, 20, 32, 40, 256].map(|px| set.pick(px, false).width), [16, 16, 32, 32, 48, 48]);
        // No image for dark themes: the light ones serve.
        assert_eq!(set.pick(20, true).width, 32);
        let dark = image(24);
        let set = set.with(dark.clone(), true);
        assert!(*set.pick(16, true) == dark && *set.pick(256, true) == dark);
        assert_eq!(set.pick(16, false).width, 16);
        // An image of the same size and theme replaces the one before.
        let replaced = image(24);
        let set = set.with(replaced.clone(), true);
        assert!(*set.pick(16, true) == replaced && set.0.len() == 4);
    }
}
