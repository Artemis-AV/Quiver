//! Quiver's engine, independent of the window around it: feeds and
//! their outputs, the show's graphics, the scoreboard reader, phone control,
//! web control, saving and updates.

pub mod account;
pub mod clock;
pub mod cloud;
pub mod feed;
pub mod gfx;
pub mod http;
pub mod logfile;
pub mod paths;
pub mod platform;
pub mod preview;
pub mod reader;
pub mod soft;
pub mod studio;
pub mod sync;
pub mod updater;
pub mod web;

pub use paths::Paths;
pub use platform::Platform;
pub use studio::Studio;
