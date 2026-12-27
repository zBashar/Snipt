//! The fixed values of Snipt's look, in one place: gaps, text sizes and how long things take. They follow Microsoft's
//! Fluent 2 for sizes and Apple's guidelines for motion; the colours and square corners stay Kashkool's own.
//! Nothing elsewhere may invent a gap, a text size or a time: it takes one from here.

/// Gaps and insets, in pixels at 100%: the only steps there are. 2, 6 and 10 are for lining icons up.
pub const GAPS: [f32; 13] = [2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 24.0, 28.0, 32.0, 40.0, 48.0];

/// Text sizes with their line heights. Weights: regular and semibold only.
pub const LABEL: f32 = 12.0; // notes under a name, key names, the size shown while selecting; line 16
pub const BODY: f32 = 14.0; // names of rows and buttons; line 20
pub const TITLE: f32 = 16.0; // titles of cards and notes; line 22
pub const HEADING: f32 = 20.0; // titles of windows; line 26

/// Nothing pressable is smaller than this.
pub const BUTTON: f32 = 32.0;

/// Seconds. Arriving is quick first and soft at the end; leaving is quicker than arriving; nothing takes 0.3 or more.
pub const ARRIVE: f64 = 0.25; // windows: menu, notes, history
pub const LEAVE: f64 = 0.15;
/// How much of the way a value goes in a second, roughly (see anim::Level): the higher, the sooner it is there.
pub const PRESS: f32 = 26.0; // a press is answered within about 0.13 s
pub const FADE: f32 = 18.0; // pointing at something: its colour only
pub const GROW: f32 = 22.0; // the toolbar beside a selection, there in about 0.15 s
pub const UNFOLD: f32 = 16.0; // the settings under the menu

/// What arrives starts at this size, faded, never from nothing; what is pressed shrinks to PRESSED.
pub const FROM: f32 = 0.95;
pub const PRESSED: f32 = 0.97;
pub const GLIDE: f32 = 26.0; // the outline travelling from one thing to the next before anything is chosen
pub const SWITCH: f32 = 20.0; // a switch going over, a chosen button filling
pub const SCROLL: f32 = 14.0; // a list following the wheel
pub const ZOOM: f32 = 16.0; // a pinned picture growing and shrinking

/// From the edge of a window to what is in it.
pub const EDGE: f32 = 16.0;
