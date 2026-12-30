//! The image block kind and its caption child block.

pub mod hotkeys;
mod image;
mod image_caption;
mod view;

pub use image::{CAPTION_VISIBLE, Image, KIND, SRC};
pub use image_caption::{IMAGE_CAPTION, ImageCaption};
