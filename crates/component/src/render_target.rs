//! The host's paint sink: the component hands over an `imaging` Scene and
//! the adapter replays it on its backend.

/// One frame's presentation target.
pub trait RenderTarget {
    /// Replay the scene; `false` = presentation failed (the component
    /// keeps the frame-needed state so the host retries).
    fn draw_scene(&mut self, scene: &imaging::record::Scene) -> bool;
}
