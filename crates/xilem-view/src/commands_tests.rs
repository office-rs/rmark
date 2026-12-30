//! Unit tests for the command queue, widget actions, callback install and
//! the shared image inbox loader.

use crate::commands::{
    command_queue, install_callbacks, MarkdownCommand, MarkdownCommandQueue, MarkdownWidgetAction,
};
use rmark_component::{
    ImageInbox, ImageLoader, InboxImageLoader, MarkdownComponent, MarkdownConfig, RenderTarget,
};
use std::sync::{Arc, Mutex};

/// A no-op presentation target: the component hands a Scene over, the test
/// only records that `render` reached it.
struct RecordingTarget;

impl RenderTarget for RecordingTarget {
    fn draw_scene(&mut self, _scene: &xilem::masonry::imaging::record::Scene) -> bool {
        true
    }
}

/// Run the queued commands against the component the way the widget's
/// `rebuild` will (the `Copy` verb is a widget-level concern, not tested
/// here).
fn drain(queue: &MarkdownCommandQueue, component: &mut MarkdownComponent) {
    for cmd in queue.lock().unwrap().drain(..) {
        if let MarkdownCommand::Component(f) = cmd {
            f(component);
        }
    }
}

#[test]
fn callbacks_queue_actions() {
    let component = &mut MarkdownComponent::new_native(MarkdownConfig::default());
    let pending: Arc<Mutex<Vec<MarkdownWidgetAction>>> = Arc::new(Mutex::new(Vec::new()));
    install_callbacks(component, pending.clone());

    // A host command loads a document; the change + outline callbacks land
    // in `pending` (revision 1 = first load).
    let queue = command_queue();
    queue
        .lock()
        .unwrap()
        .push(MarkdownCommand::component(|c| c.load_source("# T\n\ntext")));
    drain(&queue, component);
    component.render(&mut RecordingTarget);

    let actions = pending.lock().unwrap().drain(..).collect::<Vec<_>>();
    assert!(
        actions.contains(&MarkdownWidgetAction::Changed(1)),
        "expected Changed(1), got {actions:?}"
    );
    assert!(
        actions.iter().any(|a| matches!(
            a,
            MarkdownWidgetAction::OutlineChanged(items)
                if items.len() == 1 && items[0].level == 1 && items[0].id == "t" && items[0].text == "T"
        )),
        "expected OutlineChanged([level 1 \"T\"]), got {actions:?}"
    );

    // A selection command echoes through the callback; the selection move
    // also fires the format report (task 8), parked behind the same flush.
    queue
        .lock()
        .unwrap()
        .push(MarkdownCommand::component(|c| c.set_selection(Some(2..4))));
    drain(&queue, component);
    let actions = pending.lock().unwrap().drain(..).collect::<Vec<_>>();
    assert!(
        actions.contains(&MarkdownWidgetAction::SelectionChanged(Some(2..4))),
        "expected SelectionChanged(Some(2..4)), got {actions:?}"
    );
    #[cfg(feature = "editing")]
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, MarkdownWidgetAction::FormatChanged(_))),
        "a selection move reports the format state, got {actions:?}"
    );
}

/// A genuine 2×2 red PNG (color type 2, RGB) — the loader transports bytes
/// without decoding them.
const PNG_2X2: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 2, 0,
    0, 0, 253, 212, 154, 115, 0, 0, 0, 19, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 159,
    1, 140, 255, 51, 48, 0, 0, 31, 238, 3, 253, 53, 27, 0, 51, 0, 0, 0, 0, 73, 69, 78, 68, 174,
    66, 96, 130,
];

#[test]
fn inbox_loader_reads_relative_to_base() {
    let dir = std::env::temp_dir().join(format!("rmark-inbox-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.png"), PNG_2X2).unwrap();

    let inbox: ImageInbox = Arc::new(Mutex::new(Vec::new()));
    let loader = InboxImageLoader::new(inbox.clone());
    loader.set_base(dir.clone());
    loader.request("a.png");
    {
        let mut got = inbox.lock().unwrap();
        assert_eq!(got.len(), 1, "one request, one inbox entry");
        let (url, res) = got.remove(0);
        assert_eq!(url, "a.png");
        assert_eq!(res.as_deref(), Ok(PNG_2X2));
    }

    // A missing file reports Err with the io error text, not a panic.
    loader.request("missing.png");
    {
        let mut got = inbox.lock().unwrap();
        let (url, res) = got.remove(0);
        assert_eq!(url, "missing.png");
        assert!(res.is_err());
    }

    std::fs::remove_dir_all(&dir).ok();
}
