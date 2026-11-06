//! Linux implementation of the platform layer.

pub struct LinuxPlatform;

impl crate::Platform for LinuxPlatform {
    fn name(&self) -> &'static str {
        "Linux"
    }
}
