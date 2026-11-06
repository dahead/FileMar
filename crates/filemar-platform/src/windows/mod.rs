//! Windows implementation of the platform layer.

pub struct WindowsPlatform;

impl crate::Platform for WindowsPlatform {
    fn name(&self) -> &'static str {
        "Windows"
    }
}
