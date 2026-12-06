// crates/app-icons/src/lib.rs
#[doc(hidden)]
pub use bytes;

#[macro_export]
macro_rules! svg_icon {
    ($name:ident, $path:expr) => {
        pub fn $name() -> $crate::bytes::Bytes {
            $crate::bytes::Bytes::from_static(include_bytes!($path))
        }
    };
}

pub enum Tabler {}
