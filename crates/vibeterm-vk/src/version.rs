use std::fmt;

use ash::vk;

pub const BASELINE: Version = Version { major: 1, minor: 3 };

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
}

impl Version {
    pub(crate) const fn unpacked(packed: u32) -> Self {
        Self {
            major: vk::api_version_major(packed),
            minor: vk::api_version_minor(packed),
        }
    }

    pub(crate) const fn packed(self) -> u32 {
        vk::make_api_version(0, self.major, self.minor, 0)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Vulkan {}.{}", self.major, self.minor)
    }
}

#[cfg(test)]
mod tests {
    use super::{BASELINE, Version};

    #[test]
    fn a_version_is_the_same_packed_and_unpacked_and_ordered_by_its_major_first() {
        assert_eq!(Version::unpacked(BASELINE.packed()), BASELINE);
        assert!(Version { major: 2, minor: 0 } > BASELINE);
        assert!(Version { major: 1, minor: 2 } < BASELINE);
    }
}
