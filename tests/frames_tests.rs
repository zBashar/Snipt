//! Artboards and previews: drawn canvases to find them on, and a way to try a picture of a real program.
use crate::*;
use snipt::flyouts::flyout_panels;
use snipt::frames::frames;

/// snipt-tests.exe frames picture x y width height: the artboards in that part of a picture of the screen, and how long it took.
pub fn frames_in(a: &[String]) -> i32 {
    let Some(image) = snipt::output::load_image_file(&a[0], None) else { return 1 };
    let n = |i: usize| a[i].parse::<i32>().unwrap_or(0);
    let start = std::time::Instant::now();
    let found = frames(&image, bx(n(1), n(2), n(3), n(4)));
    println!("{} frames in {:.1} ms", found.len(), start.elapsed().as_secs_f64() * 1000.0);
    for r in found {
        println!("{} {} {} {}", r.left, r.top, r.w(), r.h());
    }
    0
}

/// Stands for a design or video program.
const STUDIO: HWND = HWND(0x7FFFFFF3usize as *mut _);

/// The one a click would take: the largest with this point in it.
fn at(frames: &[Rect], x: i32, y: i32) -> Rect {
    frames.iter().copied().find(|r| r.has(point(x, y))).unwrap_or_default()
}

/// Artwork that fills a rectangle: a colour that changes from top to bottom, and a few things on it.
fn artwork(s: &Surface, r: &Rect, colour: Argb) {
    for y in 0..r.h() {
        s.fill(&bx(r.left, r.top + y, r.w(), 1), colour + 0x010101 * (y * 40 / r.h()) as u32);
    }
    s.fill(&bx(r.left + r.w() / 5, r.top + r.h() / 4, r.w() / 2, r.h() / 6), 0xFFF2D94A);
    s.fill(&bx(r.left + r.w() / 3, r.top + r.h() / 2, r.w() / 2, r.h() / 5), 0xFFFFFFFF);
}

const CANVAS: Rect = Rect { left: 60, top: 80, right: 1260, bottom: 860 };
const LAYERS: Rect = Rect { left: 1340, top: 80, right: 1600, bottom: 860 };
const BOARDS: [Rect; 6] = [
    Rect { left: 120, top: 160, right: 360, bottom: 460 },
    Rect { left: 400, top: 160, right: 640, bottom: 580 },
    Rect { left: 680, top: 160, right: 920, bottom: 580 },
    Rect { left: 960, top: 160, right: 1200, bottom: 460 },
    Rect { left: 120, top: 640, right: 420, bottom: 860 },
    Rect { left: 960, top: 640, right: 1200, bottom: 760 },
];

/// A design program: toolbar, canvas with artboards on it, panels at the side.
fn studio() -> ImageRef {
    let mut s = Surface::default();
    s.create(1600, 900);
    s.begin(None);
    s.fill(&bx(0, 0, 1600, 900), 0xFF323232);
    s.fill(&CANVAS, 0xFF383838);
    s.fill(&LAYERS, 0xFF424242);
    for i in 0..9 {
        s.fill(&bx(1360, 110 + 60 * i, 44, 44), 0xFF2F6FED); // thumbnails
    }
    for (i, r) in BOARDS.iter().enumerate() {
        s.say(&format!("0{} - Story", i + 1), &bx(r.left, r.top - 24, 200, 20), 11.0, 0xFFDDDDDD, Align::Left);
        s.fill(&r.grow(1).clip(&CANVAS), if i == 1 { 0xFF000000 } else { 0xFF919191 }); // the outline, black around the one in use
        if i == 0 {
            s.fill(r, 0xFFFFFFFF);
        } else {
            artwork(&s, r, if i == 3 { 0xFF1A1A1A } else { 0xFF4C8C72 + i as u32 * 0x1A0408 });
        }
    }
    s.fill(&bx(300, 380, 180, 60), 0xFFE0483A); // lies across the gap between the first two
    s.fill(&bx(1130, 130, 110, 90), 0xFF7A3DB8); // and over a corner of the fourth
    s.frame(&bx(670, 150, 260, 440), 0xFF4F80FF, 1); // a selection around the third
    s.fill(&bx(990, 740, 180, 44), 0xFF262626); // a toolbar over the bottom of the last
    s.fill(&bx(60, 520, 1200, 1), 0xFF4AFFFF); // a guide
    s.end();
    shot(&s, "frames-1-studio");
    ImageRef::new(s.to_image())
}

/// The panel of a canvas the way it often is: scroll bars in it, two rows close together, and the second one runs out of sight.
const PANEL: Rect = Rect { left: 0, top: 80, right: 1300, bottom: 880 };
const ROWS: [Rect; 6] = [
    Rect { left: 200, top: 150, right: 520, bottom: 560 },
    Rect { left: 540, top: 150, right: 860, bottom: 560 },
    Rect { left: 880, top: 150, right: 1200, bottom: 560 },
    Rect { left: 200, top: 580, right: 520, bottom: 850 },
    Rect { left: 540, top: 580, right: 860, bottom: 850 },
    Rect { left: 880, top: 580, right: 1200, bottom: 850 },
];

fn crowded() -> ImageRef {
    let mut s = Surface::default();
    s.create(1600, 900);
    s.begin(None);
    s.fill(&bx(0, 0, 1600, 900), 0xFF323232);
    s.fill(&bx(1, 80, 1280, 770), 0xFF383838); // the scroll bars are what is left of the panel
    for (i, r) in ROWS.iter().enumerate() {
        s.fill(&rect(r.left - 2, r.top + 4, r.right + 1, (r.bottom + 2).min(850)), 0xFF2D2D2D); // a shadow, which starts lower
        s.fill(&rect(r.left - 1, r.top - 1, r.right + 1, (r.bottom + 1).min(850)), if i == 0 { 0xFF4F80FF } else { 0xFF919191 });
        artwork(&s, r, 0xFF4C8C72 + i as u32 * 0x1A0408);
    }
    for (i, r) in ROWS.iter().enumerate() {
        // the names of the second row touch the first
        let y = if i < 3 { r.top - 24 } else { r.top - 18 };
        s.say(&format!("0{} - Four Seasons", i + 1), &bx(r.left, y, 200, 14), 10.0, 0xFFDDDDDD, Align::Left);
        s.fill(&bx(r.left + 1, y + 1, 60, 5), 0xFFDDDDDD);
    }
    s.fill(&bx(480, 826, 200, 24), 0xFF262626); // a toolbar over two of them
    s.end();
    shot(&s, "frames-4-crowded");
    ImageRef::new(s.to_image())
}

const MONITOR: Rect = Rect { left: 820, top: 40, right: 1580, bottom: 540 };
const TIMELINE: Rect = Rect { left: 420, top: 550, right: 1580, bottom: 890 };
const PICTURE: Rect = Rect { left: 880, top: 90, right: 1520, bottom: 450 };

/// A video program: a preview with its controls, and a timeline.
fn suite(around: Argb, upright: bool) -> ImageRef {
    let mut s = Surface::default();
    s.create(1600, 900);
    s.begin(None);
    s.fill(&bx(0, 0, 1600, 900), 0xFF0E0E0E);
    s.fill(&MONITOR, around);
    s.fill(&TIMELINE, 0xFF1D1D1D);
    s.say("Program: Reel 01", &bx(836, 46, 300, 24), 12.0, 0xFFCCCCCC, Align::Left);
    let r = if upright { bx(1100, 90, 200, 360) } else { PICTURE };
    artwork(&s, &r, 0xFF203040);
    if !upright {
        // a wide film
        s.fill(&bx(r.left, r.top, r.w(), 40), 0xFF000000);
        s.fill(&bx(r.left, r.bottom - 40, r.w(), 40), 0xFF000000);
    }
    for i in 0..9 {
        s.fill(&bx(1040 + 36 * i, 490, 20, 20), 0xFFB0B0B0);
    }
    for i in 0..4 {
        s.fill(&bx(480 + 250 * i, 640 + 70 * (i % 2), 240, 60), 0xFF5A4FCF); // clips
    }
    s.end();
    shot(&s, if upright { "frames-3-suite-upright" } else { "frames-2-suite" });
    ImageRef::new(s.to_image())
}

/// The Start menu and the like: a panel with a thin line around it and round corners, in the middle of a window with room to spare.
fn flyout(s: &Surface, r: &Rect, colour: Argb, border: Argb) {
    for y in 0..r.h() {
        let from = y.min(r.h() - 1 - y);
        let inset = if from < 8 { 8 - (64.0 - ((8 - from) * (8 - from)) as f64).sqrt() as i32 } else { 0 };
        s.fill(&bx(r.left + inset, r.top + y, r.w() - 2 * inset, 1), border);
        if from > 0 {
            s.fill(&bx(r.left + inset + 1, r.top + y, r.w() - 2 * inset - 2, 1), colour);
        }
    }
}

fn test_flyouts() {
    for dark in [false, true] {
        for busy in [false, true] {
            let mut s = Surface::default();
            s.create(1024, 768);
            s.begin(None);
            s.fill(&bx(0, 0, 1024, 768), 0xFF3A6EA5);
            if busy {
                for i in 0..6000i32 {
                    s.fill(&bx(i * 7919 % 1024, i * 104729 % 768, 3 + i % 11, 2 + i % 5), 0xFF000000 | (i as u32).wrapping_mul(2654435761) >> 8);
                }
            }
            s.fill(&bx(100, 60, 800, 500), 0xFFFFFFFF); // a program behind it
            let (colour, border) = if dark { (0xFF202020, 0xFF454545) } else { (0xFFF0F0F0, 0xFFB8B8B8) };
            let (start, notes, calendar) = (bx(191, 38, 642, 670), bx(676, 364, 336, 232), bx(676, 608, 336, 100));
            fn found(s: &mut Surface, window: Rect) -> Vec<Rect> {
                s.end();
                let list = flyout_panels(&s.to_image(), window, 1.0);
                s.begin(None);
                list
            }
            check!(found(&mut s, rect(112, 26, 912, 720)).is_empty()); // nothing there yet
            flyout(&s, &notes, colour, border);
            flyout(&s, &calendar, colour, border);
            let two = found(&mut s, rect(664, 0, 1024, 720));
            check!(two.len() == 2 && two[0] == notes && two[1] == calendar);
            flyout(&s, &start, colour, border);
            s.fill(&bx(192, 640, 640, 1), border); // the line above your name
            s.fill(&bx(224, 71, 576, 32), if dark { 0xFF303030 } else { 0xFFFFFFFF }); // the search box
            let one = found(&mut s, rect(112, 26, 912, 720));
            check!(one.len() == 1 && one[0] == start);
            check!(found(&mut s, rect(5000, 0, 6000, 720)).is_empty() && found(&mut s, rect(0, 0, 30, 30)).is_empty());
            s.end();
        }
    }
}

fn pointed(o: &mut Overlay, x: i32, y: i32) -> Rect {
    o.drag(point(x, y), false);
    o.pointed()
}

pub fn test_frames() {
    test_flyouts();
    let screens = [Screen { bounds: bx(0, 0, 1600, 900), work: bx(0, 0, 1600, 852), scale: 1.0, primary: true }];
    let part = |r: Rect| snipt::parts::Part { window: STUDIO.0 as isize, r, panel: true, scrolls: false, frame: false };
    {
        let studio = studio();
        let found = frames(&studio, CANVAS);
        for board in BOARDS {
            check!(at(&found, (board.left + board.right) / 2, board.top + 20) == board && at(&found, board.left + 4, board.bottom - 50) == board);
        }
        check!(at(&found, 380, 300).empty() && at(&found, 1230, 700).empty()); // the gaps
        check!(frames(&studio, rect(0, 0, 20, 20)).is_empty() && frames(&studio, rect(5000, 0, 6000, 900)).is_empty() && frames(&studio, bx(1262, 84, 70, 700)).is_empty());

        // The whole way: pointing, the wheel and a click
        let mut windows = [GrabbableWindow { bounds: bx(0, 0, 1600, 900), rounded: false, hwnd: STUDIO, caption: 32, canvas: Canvas::Artboards, ..Default::default() }];
        let open = |o: &mut Overlay, windows: &[GrabbableWindow]| {
            o.load(studio.clone(), &screens, windows, point(1300, 400));
            o.learn(vec![part(CANVAS), part(LAYERS)], point(0, 0));
        };
        {
            let got: Rc<RefCell<(Rect, Option<ImageRef>)>> = Rc::default();
            let theirs = got.clone();
            let mut o = Box::new(Overlay::new(Mode::Area, Box::new(move |_, image, r, _| *theirs.borrow_mut() = (r, image))));
            open(&mut o, &windows);
            check!(pointed(&mut o, 520, 300) == BOARDS[1]);
            o.render(&bx(0, 0, 1600, 900));
            shot(&o.back, "overlay-11-artboard");
            check!(pointed(&mut o, 380, 300) == CANVAS && pointed(&mut o, 1382, 130) == LAYERS); // between them all of the canvas, and a panel stays a panel
            pointed(&mut o, 160, 200);
            o.wheel(1);
            check!(o.pointed() == CANVAS);
            o.wheel(-1);
            check!(o.pointed() == BOARDS[0]);
            o.down(point(160, 200));
            o.up(point(160, 200), false);
            o.complete(Finish::Copy);
            let (taken, result) = got.borrow().clone();
            check!(result.as_ref().is_some_and(|r| r.w == 240 && r.h == 300) && taken == BOARDS[0]);
            if let Some(result) = result {
                check!(result.at(0, 0) == 0xFFFFFFFF && result.at(239, 299) == 0xFFFFFFFF); // no outline, no canvas
            }
        }
        {
            let mut o = Box::new(Overlay::new(Mode::LongPage, Box::new(|_, _, _, _| {}))); // an artboard does not scroll
            open(&mut o, &windows);
            check!(pointed(&mut o, 520, 300) != BOARDS[1]);
        }
        windows[0].canvas = Canvas::None; // any other program is left as it was
        let mut o = Box::new(Overlay::new(Mode::Area, Box::new(|_, _, _, _| {})));
        open(&mut o, &windows);
        check!(pointed(&mut o, 520, 300) == CANVAS);
    }
    {
        let crowded = crowded();
        for pane in [PANEL, bx(1, 80, 1280, 770), bx(0, 0, 1600, 900)] {
            let found = frames(&crowded, pane);
            for board in ROWS {
                check!(at(&found, (board.left + board.right) / 2, board.top + 20) == board && at(&found, board.left + 6, board.top + 200) == board);
            }
            check!(at(&found, 100, 400).empty() && at(&found, 530, 300).empty()); // the canvas is not a picture
        }
    }
    for around in [0xFF1D1D1Du32, 0xFF262626, 0xFF535353] {
        for upright in [false, true] {
            let mut o = Box::new(Overlay::new(Mode::Video, Box::new(|_, _, _, _| {})));
            let picture = if upright { bx(1100, 90, 200, 360) } else { PICTURE };
            let windows = [GrabbableWindow { bounds: bx(0, 0, 1600, 900), rounded: false, hwnd: STUDIO, caption: 32, canvas: Canvas::Preview, ..Default::default() }];
            o.load(suite(around, upright), &screens, &windows, point(10, 400));
            o.learn(vec![part(MONITOR), part(TIMELINE)], point(0, 0));
            check!(pointed(&mut o, 1200, 270) == picture && pointed(&mut o, 1200, 100) == picture); // the black bars belong to it
            check!(pointed(&mut o, 840, 300) == MONITOR && pointed(&mut o, 1060, 500) == MONITOR);
            check!(pointed(&mut o, 600, 670) == TIMELINE); // a clip is not a preview
            if around == 0xFF1D1D1D && !upright {
                pointed(&mut o, 1200, 270);
                o.render(&bx(0, 0, 1600, 900));
                shot(&o.back, "overlay-12-preview");
            }
        }
    }
    {
        // Up close: nothing but part of one artboard, or its edge
        let mut s = Surface::default();
        s.create(1200, 800);
        s.begin(None);
        s.fill(&bx(0, 0, 1200, 800), 0xFFFFFFFF);
        s.end();
        check!(frames(&s.to_image(), bx(0, 0, 1200, 800)).is_empty());
        s.begin(None);
        s.fill(&bx(0, 0, 150, 800), 0xFF383838);
        s.fill(&bx(150, 0, 1, 800), 0xFF919191);
        s.end();
        check!(at(&frames(&s.to_image(), bx(0, 0, 1200, 800)), 600, 400) == bx(151, 0, 1049, 800));
    }
}
