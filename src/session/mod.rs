//! A live session for the gallery renderer (docs/archive/projects/live-session.md):
//! a config kept between calls, edited by key and by pointer gestures,
//! and drawn a frame at a time. This module is the part without a GPU --
//! the document and its edits ([`Doc`]), the controls a canvas exposes,
//! the gestures -- and the frames ([`Frames`]): one frame's GPU work a
//! call, the picture so far.

mod controls;
mod edit;
mod frame;
mod gesture;
mod pace;
mod source;
mod timeline;

pub use controls::{control, Control, ControlKind, CONTROLS};
pub use edit::{Change, Doc, Edited};
pub use frame::{FrameOut, Frames, Target, TimelineFrame, AUTO_SAMPLES_PER_PIXEL, EDIT_WINDOW_MS, ITERATIONS_PER_THREAD};
pub use timeline::{info_of as animation_info_of, DEFAULT_FPS};
pub use gesture::edit_for as gesture_edit;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod frame_tests;
