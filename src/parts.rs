//! What a window is made of: its panels, lists and toolbars, so that one of them can be captured on its own.
use crate::WM_PARTS;
use crate::base::*;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

#[derive(Clone, Copy, Debug, Default)]
pub struct Part {
    /// The window it is in.
    pub window: isize,
    pub r: Rect,
    /// What people mean by "that panel". Anything else takes a turn of the mouse wheel to reach.
    pub panel: bool,
    /// There is more of it below what can be seen.
    pub scrolls: bool,
    /// An artboard, or the picture in a preview.
    pub frame: bool,
}

/// The windows inside a window. The answer is immediate, but newer programs draw everything into one.
pub fn child_windows(window: HWND) -> Vec<Part> {
    let mut seen: Vec<(HWND, Rect)> = Vec::new();
    let mut whole = RECT::default();
    if unsafe { GetWindowRect(window, &mut whole) }.is_err() {
        return Vec::new();
    }
    seen.push((window, Rect::of(whole)));
    // each one comes after the window it is in
    unsafe extern "system" fn each(child: HWND, out: LPARAM) -> BOOL {
        unsafe {
            let list = &mut *(out.0 as *mut Vec<(HWND, Rect)>);
            if !IsWindowVisible(child).as_bool() {
                return BOOL(1);
            }
            let parent = GetAncestor(child, GA_PARENT);
            let mut r = window_rect(child);
            if let Some(found) = list.iter().rev().find(|s| s.0 == parent) {
                r = r.clip(&found.1);
            }
            if !r.empty() {
                list.push((child, r));
            }
            BOOL((list.len() < 2000) as i32)
        }
    }
    unsafe { _ = EnumChildWindows(Some(window), Some(each), LPARAM(&mut seen as *mut _ as isize)) };
    seen[1..].iter().map(|s| Part { window: window.0 as isize, r: s.1, panel: true, scrolls: false, frame: false }).collect()
}

// ---------------------------------------------------------------- asking the program

#[derive(Default)]
struct Asked {
    quit: bool,
    asked: bool, // there is a question nobody has started on
    window: isize,
    bounds: Rect,
    p: Point,
    found: Vec<Part>,
}

struct State {
    lock: Mutex<Asked>,
    wake: Condvar,
    tell: Win,
}

/// Asks the program itself about the rest, the way a screen reader does. That happens on a thread of its own, because a busy
/// program can take its time to answer. It reads where things are and what kind they are, never what they say.
pub struct PartFinder {
    state: Arc<State>,
}

struct Node {
    element: Option<IUIAutomationElement>,
    r: Rect,
    panel: bool,
    scrolls: bool,
    found: u64,
    opened: u64, // when it was last asked what is inside
    inside: Vec<Node>,
}
impl Node {
    fn new(element: Option<IUIAutomationElement>) -> Node {
        Node { element, r: Rect::default(), panel: false, scrolls: false, found: ticks(), opened: 0, inside: Vec::new() }
    }
}

struct Digger {
    state: Arc<State>,
    automation: Option<IUIAutomation2>,
    request: Option<IUIAutomationCacheRequest>,
    everything: Option<IUIAutomationCondition>,
    windows: Vec<(isize, Box<Node>)>,
    waking: bool, // browsers know nothing about a page until they are asked, and then a little more each moment
}

fn big(r: &Rect) -> bool {
    r.w() >= 200 && r.h() >= 150
}

fn scrolls(node: &Node) -> bool {
    let Some(element) = &node.element else { return false };
    unsafe { element.GetCurrentPropertyValue(UIA_ScrollVerticallyScrollablePropertyId).ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false) }
}

impl Digger {
    fn new(state: Arc<State>) -> Digger {
        let mut d = Digger { state, automation: None, request: None, everything: None, windows: Vec::new(), waking: false };
        unsafe {
            let Ok(automation) = CoCreateInstance::<_, IUIAutomation2>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) else { return d };
            _ = automation.SetAutoSetFocus(false);
            _ = automation.SetConnectionTimeout(600);
            _ = automation.SetTransactionTimeout(1000);
            d.everything = automation.CreateTrueCondition().ok();
            if let (Ok(request), Some(everything)) = (automation.CreateCacheRequest(), &d.everything) {
                for id in [UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId, UIA_IsOffscreenPropertyId, UIA_ScrollVerticallyScrollablePropertyId] {
                    _ = request.AddProperty(id);
                }
                _ = request.SetTreeFilter(everything); // the shortened view leaves out the page itself, which is what scrolls
                d.request = Some(request);
            }
            d.automation = Some(automation);
        }
        d
    }

    fn interrupted(&self) -> bool {
        let s = self.state.lock.lock().unwrap();
        s.quit || s.asked
    }

    /// Hands over what is known so far, so that a slow answer further in does not hold up the rest.
    fn tell(&self, found: &mut Vec<Part>) {
        if found.is_empty() {
            return;
        }
        let tell = {
            let mut s = self.state.lock.lock().unwrap();
            let tell = !s.quit && s.found.is_empty(); // otherwise it has yet to collect the last ones
            s.found.append(found);
            tell
        };
        if tell {
            post(self.state.tell.hwnd(), WM_PARTS, 0, 0);
        }
    }

    fn open(&self, node: &mut Node) {
        node.opened = ticks();
        node.inside.clear();
        let (Some(element), Some(everything), Some(request)) = (&node.element, &self.everything, &self.request) else { return };
        unsafe {
            let Ok(children) = element.FindAllBuildCache(TreeScope_Children, everything, request) else { return };
            let count = children.Length().unwrap_or(0);
            for i in 0..count.min(3000) {
                let Ok(element) = children.GetElement(i) else { continue };
                if element.CachedIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
                    continue; // the pages behind the other tabs
                }
                let mut child = Node::new(None);
                child.r = element.CachedBoundingRectangle().map(Rect::of).unwrap_or_default();
                let kind = element.CachedControlType().unwrap_or_default();
                child.scrolls = element.GetCachedPropertyValue(UIA_ScrollVerticallyScrollablePropertyId).ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false);
                child.panel = [
                    UIA_PaneControlTypeId,
                    UIA_ListControlTypeId,
                    UIA_TreeControlTypeId,
                    UIA_ToolBarControlTypeId,
                    UIA_DocumentControlTypeId,
                    UIA_TableControlTypeId,
                    UIA_DataGridControlTypeId,
                    UIA_TabControlTypeId,
                    UIA_WindowControlTypeId,
                    UIA_MenuControlTypeId,
                    UIA_EditControlTypeId,
                    UIA_CustomControlTypeId,
                    UIA_AppBarControlTypeId,
                ]
                .contains(&kind);
                child.element = Some(element);
                node.inside.push(child);
            }
        }
    }

    /// Only follows what is under the pointer, so even a huge page answers quickly.
    fn dig(&self, node: &mut Node, window: isize, visible: Rect, p: Point, out: &mut Vec<Part>, depth: i32) {
        if node.opened == 0 {
            self.tell(out);
            self.open(node);
        }
        for child in &mut node.inside {
            if self.interrupted() {
                return;
            }
            let r = if child.r.empty() { visible } else { child.r.clip(&visible) };
            if !r.has(p) {
                continue;
            }
            if self.waking && child.opened != 0 && big(&r) {
                // by now it may know more, about itself too
                if child.inside.is_empty() {
                    self.open(child);
                }
                if !child.scrolls {
                    child.scrolls = scrolls(child);
                }
            }
            if !child.r.empty() && r.w() >= 24 && r.h() >= 16 {
                out.push(Part { window, r, panel: child.panel, scrolls: child.scrolls, frame: false });
            }
            if depth < 64 && r.w() >= 40 && r.h() >= 24 {
                self.dig(child, window, r, p, out, depth + 1);
            }
        }
    }

    fn root(&mut self, window: isize) -> *mut Node {
        if let Some(known) = self.windows.iter_mut().find(|k| k.0 == window) {
            return &mut *known.1;
        }
        // a program that is stuck, or runs as administrator, may not answer
        let element = self.automation.as_ref().and_then(|a| unsafe { a.ElementFromHandle(HWND(window as *mut _)).ok() });
        self.windows.push((window, Box::new(Node::new(element))));
        &mut *self.windows.last_mut().unwrap().1
    }

    fn ask(&mut self, window: isize, bounds: Rect, p: Point) {
        let mut out = Vec::new();
        self.waking = false;
        if self.request.is_none() || self.everything.is_none() {
            return;
        }
        let root = unsafe { &mut *self.root(window) };
        if root.element.is_some() {
            self.dig(root, window, bounds, p, &mut out, 0);
        }
        // Browsers, and the many apps built on one, keep the page in a window of its own and only tell those who ask that one.
        struct Search {
            p: Point,
            page: HWND,
        }
        unsafe extern "system" fn each(child: HWND, to: LPARAM) -> BOOL {
            unsafe {
                let s = &mut *(to.0 as *mut Search);
                if class_of(child) != "Chrome_RenderWidgetHostHWND" || !IsWindowVisible(child).as_bool() || !window_rect(child).has(s.p) {
                    return BOOL(1);
                }
                s.page = child;
                BOOL(0)
            }
        }
        let mut search = Search { p, page: HWND::default() };
        unsafe { _ = EnumChildWindows(Some(HWND(window as *mut _)), Some(each), LPARAM(&mut search as *mut _ as isize)) };
        if !search.page.is_invalid() && !self.interrupted() {
            let inside = window_rect(search.page);
            let page = unsafe { &mut *self.root(search.page.0 as isize) };
            if page.element.is_some() && !inside.empty() {
                self.waking = ticks() - page.found < 1500;
                if self.waking && page.inside.is_empty() {
                    page.opened = 0;
                }
                out.push(Part { window, r: inside.clip(&bounds), panel: true, scrolls: scrolls(page), frame: false });
                self.dig(page, window, inside.clip(&bounds), p, &mut out, 0);
            }
        }
        self.tell(&mut out);
    }
}

fn work(state: Arc<State>) {
    unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
    {
        let mut digger = Digger::new(state.clone());
        let mut again = 0;
        let mut s = state.lock.lock().unwrap();
        while !s.quit {
            if !s.asked {
                let timeout;
                if again > 0 {
                    let (guard, result) = state.wake.wait_timeout(s, Duration::from_millis(200)).unwrap();
                    s = guard;
                    timeout = result.timed_out();
                } else {
                    s = state.wake.wait(s).unwrap();
                    timeout = false;
                }
                if s.quit || (!s.asked && !timeout) {
                    continue;
                }
                if !s.asked {
                    again -= 1;
                }
            }
            if s.asked {
                again = 8;
            }
            s.asked = false;
            let (window, bounds, p) = (s.window, s.bounds, s.p);
            drop(s);
            digger.ask(window, bounds, p);
            s = state.lock.lock().unwrap();
            if !digger.waking {
                again = 0;
            }
        }
    }
    unsafe { CoUninitialize() };
}

impl PartFinder {
    /// `tell` gets a WM_PARTS when there is something new to collect.
    pub fn new(tell: HWND) -> PartFinder {
        let state = Arc::new(State { lock: Mutex::new(Asked::default()), wake: Condvar::new(), tell: Win::of(tell) });
        let theirs = state.clone();
        _ = std::thread::Builder::new().spawn(move || work(theirs));
        PartFinder { state }
    }

    /// All in screen coordinates.
    pub fn look(&self, window: HWND, bounds: Rect, p: Point) {
        {
            let mut s = self.state.lock.lock().unwrap();
            s.window = window.0 as isize;
            s.bounds = bounds;
            s.p = p;
            s.asked = true;
        }
        self.state.wake.notify_one();
    }

    pub fn collect(&self) -> Vec<Part> {
        std::mem::take(&mut self.state.lock.lock().unwrap().found)
    }
}

impl Drop for PartFinder {
    /// Does not wait: the thread lets go of everything when the program it asked has answered.
    fn drop(&mut self) {
        self.state.lock.lock().unwrap().quit = true;
        self.state.wake.notify_one();
    }
}
