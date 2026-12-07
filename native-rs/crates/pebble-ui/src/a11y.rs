// Screen readers (Narrator, NVDA) and UI Automation see the custom-drawn UI through AccessKit: each view describes what
// it shows as a small tree of items with names and roles; buttons can be pressed from the screen reader.
use crate::layout::Frame;
pub use accesskit::{Live, Role};
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, TreeId, TreeInfo, TreeUpdate};
use accesskit_windows::SubclassingAdapter;
use std::sync::{Arc, Mutex};

/// What a view shows, for assistive technology. ids must be unique and stable while the item stays.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: u64,
    pub role: Role,
    pub label: String,
    /// in app px, relative to the window
    pub frame: Frame,
    pub clickable: bool,
    /// a toggle (a pressed button, a checkbox) and whether it is on
    pub toggled: Option<bool>,
    /// what a slider or a field shows ("40%", "1:23")
    pub value: Option<String>,
    /// a live region: a screen reader reads a change of its label by itself (polite waits, assertive interrupts)
    pub live: Option<Live>,
    /// the keyboard shortcut that does what the item does ("Ctrl+Alt+Y")
    pub shortcut: Option<String>,
    pub children: Vec<Item>,
}

impl Item {
    pub fn new(id: u64, role: Role, label: &str, frame: Frame) -> Item {
        Item { id, role, label: label.into(), frame, clickable: false, toggled: None, value: None, live: None, shortcut: None, children: vec![] }
    }
    pub fn button(id: u64, label: &str, frame: Frame) -> Item { Item { clickable: true, ..Item::new(id, Role::Button, label, frame) } }
    pub fn with(mut self, children: Vec<Item>) -> Item { self.children = children; self }
}

/// The whole tree as an AccessKit update; bounds in the window's pixels.
pub fn tree(root: &Item, focus: u64, scale: f32) -> TreeUpdate {
    fn add(item: &Item, scale: f32, out: &mut Vec<(NodeId, Node)>) {
        let mut n = Node::new(item.role);
        n.set_label(item.label.clone());
        let f = item.frame;
        let s = scale as f64;
        n.set_bounds(Rect { x0: f.x as f64 * s, y0: f.y as f64 * s, x1: (f.x + f.w) as f64 * s, y1: (f.y + f.h) as f64 * s });
        if item.clickable { n.add_action(Action::Click); n.add_action(Action::Focus); }
        if let Some(on) = item.toggled { n.set_toggled(if on { accesskit::Toggled::True } else { accesskit::Toggled::False }); }
        if let Some(v) = &item.value { n.set_value(v.clone()); }
        // AccessKit names a text (Label) node from its value: without this, lines and announcements read as blank
        else if item.role == Role::Label { n.set_value(item.label.clone()); }
        if let Some(l) = item.live { n.set_live(l); }
        // accesskit_windows 0.35 doesn't pass the shortcut on to UI Automation: the description (read after the name) does
        if let Some(k) = &item.shortcut { n.set_keyboard_shortcut(k.clone()); n.set_description(k.clone()); }
        n.set_children(item.children.iter().map(|c| NodeId(c.id)).collect::<Vec<_>>());
        out.push((NodeId(item.id), n));
        for c in &item.children { add(c, scale, out); }
    }
    let mut nodes = vec![];
    add(root, scale, &mut nodes);
    // a focused item that just went (or whose id changed with its label) would make AccessKit panic: the window keeps focus
    let focus = if nodes.iter().any(|(id, _)| id.0 == focus) { focus } else { root.id };
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo { root: NodeId(root.id), toolkit_name: Some("pebble-ui".into()), toolkit_version: Some(env!("CARGO_PKG_VERSION").into()) }),
        tree_id: TreeId::ROOT,
        focus: NodeId(focus),
    }
}

struct Activation(Arc<Mutex<TreeUpdate>>);
impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> { Some(self.0.lock().unwrap().clone()) }
}

struct Actions<F>(F);
impl<F: Fn(u64) + Send> ActionHandler for Actions<F> {
    fn do_action(&mut self, r: ActionRequest) { if r.action == Action::Click { (self.0)(r.target_node.0) } }
}

pub struct A11y {
    adapter: SubclassingAdapter,
    latest: Arc<Mutex<TreeUpdate>>,
}

impl A11y {
    /// Before the window is first shown. `pressed` gets a clickable item's id, on any thread.
    pub fn new(hwnd: windows::Win32::Foundation::HWND, root: &Item, scale: f32, pressed: impl Fn(u64) + Send + 'static) -> A11y {
        let latest = Arc::new(Mutex::new(tree(root, root.id, scale)));
        let adapter = SubclassingAdapter::new(accesskit_windows::HWND(hwnd.0), Activation(latest.clone()), Actions(pressed));
        A11y { adapter, latest }
    }

    /// Call when what the view shows changed (not every frame).
    pub fn update(&mut self, root: &Item, focus: u64, scale: f32) {
        let t = tree(root, focus, scale);
        *self.latest.lock().unwrap() = t.clone();
        if let Some(events) = self.adapter.update_if_active(|| t) { events.raise(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_become_nodes_with_scaled_bounds() {
        let root = Item::new(1, Role::Window, "Pebble", Frame { x: 0.0, y: 0.0, w: 400.0, h: 100.0 })
            .with(vec![Item::button(2, "Allow", Frame { x: 10.0, y: 20.0, w: 120.0, h: 28.0 })]);
        let t = tree(&root, 2, 1.5);
        assert_eq!(t.nodes.len(), 2);
        assert_eq!(t.focus, NodeId(2));
        let allow = &t.nodes[1].1;
        assert_eq!(allow.label(), Some("Allow"));
        assert_eq!(allow.bounds(), Some(Rect { x0: 15.0, y0: 30.0, x1: 195.0, y1: 72.0 }));
        assert!(allow.supports_action(Action::Click));
        assert_eq!(t.nodes[0].1.children(), &[NodeId(2)]);
        assert_eq!(tree(&root, 7, 1.0).focus, NodeId(1), "a focus that went falls back to the window");
    }
}
