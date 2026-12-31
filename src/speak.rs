//! What a window is made of, for screen readers and for programs that ask Windows for the parts of another one. Snipt
//! draws everything itself, so without this each of its windows would be one blank surface to them. As in Dockt.
//!
//! Nothing of it is loaded or worked out until somebody asks. From then on every drawing notes what can be pressed, how
//! it is called and where it lies, and the answers come from those notes on whatever thread Windows asks: a window is
//! never held up by a question, and a question never waits for a window.
#![allow(non_upper_case_globals)] // the names Windows gave its numbers
use crate::base::{Rect, post};
use crate::words::{S, l as word};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    #[default]
    Button,
    /// One of several choices.
    Choice,
    Switch,
    Slider,
    Row,
}

/// One thing in a window.
#[derive(Clone, Default, Debug)]
pub struct Part {
    pub kind: Kind,
    pub name: String,
    /// What a slider says now.
    pub says: String,
    pub on: bool,
    /// It has the keyboard, or is the one Enter would take.
    pub focus: bool,
    /// Where it lies, in the window's own pixels.
    pub place: Rect,
    /// Its number in the window: pressing it sends this back.
    pub id: i32,
}

#[derive(Default)]
struct Noted {
    parts: Vec<Part>,
}

static ASKED: AtomicBool = AtomicBool::new(false);
/// What each window last noted, by its handle.
static KNOWN: Mutex<Option<HashMap<isize, Arc<Noted>>>> = Mutex::new(None);

/// Somebody has asked, so every drawing notes what is there.
pub fn asked() -> bool {
    ASKED.load(Ordering::Relaxed)
}

/// Notes what a window shows. What has the keyboard now is told to whoever listens.
pub fn note(h: HWND, parts: Vec<Part>) {
    let focus = parts.iter().position(|p| p.focus);
    let mut moved = false;
    if let Ok(mut known) = KNOWN.lock() {
        let all = known.get_or_insert_default();
        let before = all.get(&(h.0 as isize));
        let name = |n: &Noted| n.parts.iter().find(|p| p.focus).map(|p| (p.id, p.name.clone(), p.says.clone(), p.on));
        let now = Noted { parts };
        moved = focus.is_some() && before.is_none_or(|b| name(b) != name(&now));
        all.insert(h.0 as isize, Arc::new(now));
    }
    if moved && let (Some(n), Some(doors)) = (focus, doors()) {
        let piece: IRawElementProviderSimple = Piece::new(h, Some(n)).into();
        unsafe { _ = (doors.raise)(piece.as_raw(), UIA_AutomationFocusChangedEventId) };
    }
}

/// The doors into the part of Windows that does the asking. Using them in the usual way would load it at every start.
struct Doors {
    give: unsafe extern "system" fn(HWND, WPARAM, LPARAM, *mut c_void) -> LRESULT,
    host: unsafe extern "system" fn(HWND, *mut *mut c_void) -> HRESULT,
    raise: unsafe extern "system" fn(*mut c_void, UIA_EVENT_ID) -> HRESULT,
}

fn doors() -> Option<&'static Doors> {
    static DOORS: OnceLock<Option<Doors>> = OnceLock::new();
    DOORS
        .get_or_init(|| unsafe {
            let core = LoadLibraryW(w!("uiautomationcore.dll")).ok()?;
            Some(Doors {
                give: std::mem::transmute(GetProcAddress(core, s!("UiaReturnRawElementProvider"))?),
                host: std::mem::transmute(GetProcAddress(core, s!("UiaHostProviderFromHwnd"))?),
                raise: std::mem::transmute(GetProcAddress(core, s!("UiaRaiseAutomationEvent"))?),
            })
        })
        .as_ref()
}

/// Somebody asks Windows what this window is made of. `parts` says it for the first time; every drawing does from then on.
pub fn answer(h: HWND, w: WPARAM, l: LPARAM, parts: impl FnOnce() -> Vec<Part>) -> Option<LRESULT> {
    if l.0 as i32 != UiaRootObjectId {
        return None;
    }
    let doors = doors()?;
    ASKED.store(true, Ordering::Relaxed);
    note(h, parts());
    let root: IRawElementProviderSimple = Piece::new(h, None).into();
    Some(unsafe { (doors.give)(h, w, l, root.as_raw()) })
}

/// The window is gone, and its parts with it.
pub fn forget(h: HWND) {
    if let Ok(mut known) = KNOWN.lock()
        && let Some(all) = known.as_mut()
    {
        all.remove(&(h.0 as isize));
    }
}

/// The window (`None`) or one of its parts, by its number. Asked on any thread, so it knows the window only by its handle.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, IInvokeProvider, IToggleProvider, ISelectionItemProvider, IValueProvider)]
struct Piece {
    window: isize,
    part: Option<usize>,
}

fn nothing<T>() -> Result<T> {
    Err(Error::empty()) // "there is none", which is no failure
}

fn gone() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

impl Piece {
    fn new(window: HWND, part: Option<usize>) -> Piece {
        Piece { window: window.0 as isize, part }
    }

    fn hwnd(&self) -> HWND {
        HWND(self.window as *mut c_void)
    }

    fn known(&self) -> Result<Arc<Noted>> {
        KNOWN.lock().ok().and_then(|k| k.as_ref()?.get(&self.window).cloned()).ok_or_else(gone)
    }

    fn own(&self) -> Result<Part> {
        let n = self.part.ok_or_else(gone)?;
        self.known()?.parts.get(n).cloned().ok_or_else(gone)
    }

    fn press(&self) -> Result<()> {
        post(self.hwnd(), crate::WM_PRESS, self.own()?.id as usize, 0);
        Ok(())
    }
}

impl IRawElementProviderSimple_Impl for Piece_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let Ok(part) = self.own() else { return nothing() };
        let piece = Piece::new(self.hwnd(), self.part);
        match (part.kind, pattern) {
            (Kind::Button | Kind::Row, UIA_InvokePatternId) => IInvokeProvider::from(piece).cast(),
            (Kind::Switch, UIA_TogglePatternId) => IToggleProvider::from(piece).cast(),
            (Kind::Choice, UIA_SelectionItemPatternId) => ISelectionItemProvider::from(piece).cast(),
            (Kind::Slider, UIA_ValuePatternId) => IValueProvider::from(piece).cast(),
            _ => nothing(),
        }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let Ok(part) = self.own() else {
            // About the window itself Windows knows most.
            return Ok(match property {
                UIA_NamePropertyId if self.part.is_none() => VARIANT::from(BSTR::from("Snipt")),
                _ => VARIANT::default(),
            });
        };
        Ok(match property {
            UIA_ControlTypePropertyId => VARIANT::from(
                match part.kind {
                    Kind::Button => UIA_ButtonControlTypeId,
                    Kind::Choice => UIA_RadioButtonControlTypeId,
                    Kind::Switch => UIA_CheckBoxControlTypeId,
                    Kind::Slider => UIA_SliderControlTypeId,
                    Kind::Row => UIA_ListItemControlTypeId,
                }
                .0,
            ),
            UIA_NamePropertyId => VARIANT::from(BSTR::from(part.name.as_str())),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId | UIA_IsEnabledPropertyId | UIA_IsKeyboardFocusablePropertyId => VARIANT::from(true),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(part.focus),
            UIA_IsOffscreenPropertyId => VARIANT::from(part.place.empty()),
            UIA_ItemStatusPropertyId if part.on && part.kind == Kind::Button => VARIANT::from(BSTR::from(word(S::IsOn))),
            UIA_FrameworkIdPropertyId => VARIANT::from(BSTR::from("Snipt")),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        if self.part.is_some() {
            return nothing();
        }
        let doors = doors().ok_or_else(|| Error::from(E_NOTIMPL))?;
        unsafe {
            let mut out = std::ptr::null_mut();
            (doors.host)(self.hwnd(), &mut out).ok()?;
            Ok(IRawElementProviderSimple::from_raw(out))
        }
    }
}

impl IRawElementProviderFragment_Impl for Piece_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let count = self.known()?.parts.len();
        let to = match (self.part, direction) {
            (None, NavigateDirection_FirstChild) if count > 0 => Some(0),
            (None, NavigateDirection_LastChild) => count.checked_sub(1),
            (Some(_), NavigateDirection_Parent) => return Ok(Piece::new(self.hwnd(), None).into()),
            (Some(n), NavigateDirection_NextSibling) => Some(n + 1).filter(|n| *n < count),
            (Some(n), NavigateDirection_PreviousSibling) => n.checked_sub(1),
            _ => None,
        };
        match to {
            Some(n) => Ok(Piece::new(self.hwnd(), Some(n)).into()),
            None => nothing(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let Some(n) = self.part else { return nothing() }; // the window's own is used
        unsafe {
            let list = SafeArrayCreateVector(VT_I4, 0, 2);
            if list.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            for (i, value) in [UiaAppendRuntimeId as i32, n as i32].into_iter().enumerate() {
                SafeArrayPutElement(list, &(i as i32), &value as *const i32 as *const c_void)?;
            }
            Ok(list)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let r = match self.part {
            Some(_) => self.own()?.place,
            None => {
                let mut r = RECT::default();
                unsafe { GetClientRect(self.hwnd(), &mut r)? };
                Rect::of(r)
            }
        };
        if r.right <= r.left {
            return Ok(UiaRect::default());
        }
        let mut corner = POINT::default();
        unsafe { _ = ClientToScreen(self.hwnd(), &mut corner) }
        Ok(UiaRect { left: (corner.x + r.left) as f64, top: (corner.y + r.top) as f64, width: (r.right - r.left) as f64, height: (r.bottom - r.top) as f64 })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        nothing()
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Piece::new(self.hwnd(), None).into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Piece_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let known = self.known()?;
        let mut corner = POINT::default();
        unsafe { _ = ClientToScreen(self.hwnd(), &mut corner) }
        let (x, y) = (x as i32 - corner.x, y as i32 - corner.y);
        match known.parts.iter().position(|p| x >= p.place.left && x < p.place.right && y >= p.place.top && y < p.place.bottom) {
            Some(n) => Ok(Piece::new(self.hwnd(), Some(n)).into()),
            None => nothing(),
        }
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        match self.known()?.parts.iter().position(|p| p.focus) {
            Some(n) => Ok(Piece::new(self.hwnd(), Some(n)).into()),
            None => nothing(),
        }
    }
}

impl IInvokeProvider_Impl for Piece_Impl {
    fn Invoke(&self) -> Result<()> {
        self.press()
    }
}

impl IToggleProvider_Impl for Piece_Impl {
    fn Toggle(&self) -> Result<()> {
        self.press()
    }

    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(if self.own()?.on { ToggleState_On } else { ToggleState_Off })
    }
}

impl ISelectionItemProvider_Impl for Piece_Impl {
    fn Select(&self) -> Result<()> {
        self.press()
    }

    fn AddToSelection(&self) -> Result<()> {
        self.press()
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into())
    }

    fn IsSelected(&self) -> Result<BOOL> {
        Ok(self.own()?.on.into())
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Ok(Piece::new(self.hwnd(), None).into())
    }
}

impl IValueProvider_Impl for Piece_Impl {
    fn SetValue(&self, _: &PCWSTR) -> Result<()> {
        Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into())
    }

    fn Value(&self) -> Result<BSTR> {
        Ok(BSTR::from(self.own()?.says))
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(true.into())
    }
}
