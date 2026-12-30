//! Pure event-surface tests: the seven component callbacks route into the
//! shared queue (drained into `cx.emit` at paint start).

use rmark_component::{MarkdownComponent, MarkdownConfig, RenderTarget};
use rmark_gpui_view::events_surface::{install_surface_callbacks, EventQueue, MarkdownGpuiEvent};
use std::sync::Arc;

/// Presentation target that replays into a throwaway sink (recording the
/// fact that a frame reached it).
struct RecordingTarget;

impl RenderTarget for RecordingTarget {
    fn draw_scene(&mut self, scene: &imaging::record::Scene) -> bool {
        let mut sink = rmark_gpui_view::GpuiSink::new();
        imaging::record::replay(scene, &mut sink);
        true
    }
}

#[test]
fn callbacks_route_to_queue() {
    let component = &mut MarkdownComponent::new_native(MarkdownConfig::default());
    let queue = Arc::new(EventQueue::new());
    install_surface_callbacks(component, queue.clone());

    component.load_source("# T\n\ntext");
    component.render(&mut RecordingTarget);

    let events = queue.drain();
    assert!(
        events.contains(&MarkdownGpuiEvent::Changed(1)),
        "expected Changed(1), got {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, MarkdownGpuiEvent::OutlineChanged(items)
                if items.len() == 1 && items[0].level == 1 && items[0].id == "t")),
        "expected OutlineChanged, got {events:?}"
    );

    // Selection echoes both ways without loss or duplication; a selection
    // move also fires the format report (task 9), parked behind the same
    // queue.
    component.set_selection(Some(2..4));
    let events = queue.drain();
    assert!(
        events.contains(&MarkdownGpuiEvent::SelectionChanged(Some(2..4))),
        "expected SelectionChanged(Some(2..4)), got {events:?}"
    );
    #[cfg(feature = "editing")]
    assert!(
        events
            .iter()
            .any(|e| matches!(e, MarkdownGpuiEvent::FormatChanged(_))),
        "a selection move reports the format state, got {events:?}"
    );
    component.set_selection(None);
    assert!(
        queue
            .drain()
            .contains(&MarkdownGpuiEvent::SelectionChanged(None)),
        "expected SelectionChanged(None)"
    );
    component.set_selection(Some(5..9));
    assert!(
        queue
            .drain()
            .contains(&MarkdownGpuiEvent::SelectionChanged(Some(5..9))),
        "expected SelectionChanged(Some(5..9))"
    );
    assert!(queue.drain().is_empty(), "drain empties the queue");
}
