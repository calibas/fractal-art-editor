//! A live session for the gallery renderer (docs/projects/live-session.md):
//! a config kept between calls, edited by key and by pointer gestures,
//! and drawn a frame at a time. This module is the part without a GPU --
//! the document and its edits ([`Doc`]), the controls a canvas exposes,
//! the gestures; the frame loop builds on it.

mod controls;
mod edit;
mod gesture;

pub use controls::{control, Control, ControlKind, CONTROLS};
pub use edit::{Change, Doc, Edited};
pub use gesture::edit_for as gesture_edit;

#[cfg(test)]
mod tests;
