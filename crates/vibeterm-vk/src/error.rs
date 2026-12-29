use std::fmt;

use ash::vk;

use crate::Version;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the Vulkan loader could not be loaded")]
    LoaderMissing {
        #[source]
        source: Box<ash::LoadingError>,
    },
    #[error("the Vulkan loader offers {found}, and vibeterm needs {needed}")]
    LoaderTooOld { found: Version, needed: Version },
    #[error("no Vulkan device can draw vibeterm")]
    NoDevice,
    #[error("no Vulkan device can show anything in a window")]
    NoWindowFormat,
    #[error("the window's surface is gone")]
    SurfaceGone,
    #[error("the Vulkan device was lost")]
    DeviceLost,
    #[error("no memory of the device suits what is asked of it")]
    NoMemoryType,
    #[error("Vulkan failed while {op}")]
    Vulkan {
        op: Op,
        #[source]
        source: vk::Result,
    },
}

impl Error {
    pub fn is_for_want_of_memory(&self) -> bool {
        matches!(
            self,
            Self::NoMemoryType
                | Self::Vulkan {
                    source: vk::Result::ERROR_OUT_OF_DEVICE_MEMORY
                        | vk::Result::ERROR_OUT_OF_HOST_MEMORY,
                    ..
                }
        )
    }

    pub fn is_mended_by_a_new_device(&self) -> bool {
        matches!(self, Self::DeviceLost)
            || self.is_for_want_of_memory()
                && matches!(
                    self,
                    Self::Vulkan {
                        op: Op::TakingAnImage
                            | Op::Recording
                            | Op::Submitting
                            | Op::Presenting
                            | Op::Waiting,
                        ..
                    }
                )
    }

    pub fn costs_a_frame(&self) -> bool {
        self.is_for_want_of_memory() && !self.is_mended_by_a_new_device()
    }
}

#[cfg(feature = "faults")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    OutOfMemory,
    DeviceLost,
}

#[cfg(feature = "faults")]
impl Fault {
    pub(crate) fn error(self, op: Op) -> Error {
        match self {
            Self::OutOfMemory => op.failed()(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY),
            Self::DeviceLost => op.failed()(vk::Result::ERROR_DEVICE_LOST),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    AskingTheLoaderItsVersion,
    AskingTheSurface,
    CreatingTheInstance,
    CreatingTheSurface,
    CreatingTheDevice,
    CreatingTheSwapchain,
    CreatingThePipeline,
    CreatingABuffer,
    CreatingAPicture,
    CreatingSynchronization,
    ListingDevices,
    Allocating,
    Recording,
    Submitting,
    Waiting,
    TakingAnImage,
    Presenting,
}

impl Op {
    pub(crate) fn failed(self) -> impl FnOnce(vk::Result) -> Error {
        move |source| match source {
            vk::Result::ERROR_DEVICE_LOST => Error::DeviceLost,
            source => Error::Vulkan { op: self, source },
        }
    }
}

impl fmt::Display for Op {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::AskingTheLoaderItsVersion => "asking the loader its version",
            Self::AskingTheSurface => "asking what the window can show",
            Self::CreatingTheInstance => "creating the instance",
            Self::CreatingTheSurface => "creating the window's surface",
            Self::CreatingTheDevice => "creating the device",
            Self::CreatingTheSwapchain => "creating the swapchain",
            Self::CreatingThePipeline => "creating the pipeline",
            Self::CreatingABuffer => "creating a buffer",
            Self::CreatingAPicture => "creating a picture",
            Self::CreatingSynchronization => "creating a fence or semaphore",
            Self::ListingDevices => "listing devices",
            Self::Allocating => "allocating memory",
            Self::Recording => "recording a frame",
            Self::Submitting => "submitting a frame",
            Self::Waiting => "waiting for a frame",
            Self::TakingAnImage => "taking an image to draw on",
            Self::Presenting => "presenting a frame",
        })
    }
}

#[cfg(test)]
mod tests {
    use ash::vk;

    use super::{Error, Op};

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }

    #[test]
    fn want_of_memory_before_an_image_is_taken_costs_a_frame_and_after_builds_anew() {
        let before = [
            Op::CreatingABuffer,
            Op::CreatingAPicture,
            Op::Allocating,
            Op::CreatingTheSwapchain,
            Op::CreatingSynchronization,
            Op::AskingTheSurface,
        ];
        let after = [
            Op::TakingAnImage,
            Op::Recording,
            Op::Submitting,
            Op::Presenting,
            Op::Waiting,
        ];

        for source in [
            vk::Result::ERROR_OUT_OF_DEVICE_MEMORY,
            vk::Result::ERROR_OUT_OF_HOST_MEMORY,
        ] {
            for op in before {
                let error = Error::Vulkan { op, source };

                assert!(error.costs_a_frame(), "{op:?} {source:?}");
                assert!(!error.is_mended_by_a_new_device(), "{op:?} {source:?}");
            }

            for op in after {
                let error = Error::Vulkan { op, source };

                assert!(error.is_mended_by_a_new_device(), "{op:?} {source:?}");
                assert!(!error.costs_a_frame(), "{op:?} {source:?}");
            }
        }

        assert!(Error::NoMemoryType.costs_a_frame());
        assert!(!Error::NoMemoryType.is_mended_by_a_new_device());
        assert!(Error::DeviceLost.is_mended_by_a_new_device());
        assert!(!Error::DeviceLost.costs_a_frame());
        assert!(!Error::SurfaceGone.costs_a_frame());
        assert!(!Error::SurfaceGone.is_mended_by_a_new_device());
    }
}
