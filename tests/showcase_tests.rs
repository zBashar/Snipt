//! Pictures for the front page: the real drawing code of Snipt over a wallpaper, at 200%. Nothing is checked here.
//! `snipt-tests.exe showcase <folder> <wallpaper.jpg>` writes them as png files.
use crate::*;
use snipt::ocr::PrivateAreas;
use snipt::output::load_image_file;

const W: i32 = 3200;
const H: i32 = 1800;
const K: f32 = 2.0;

fn px(v: f32) -> i32 {
    (v * K) as i32
}

/// The same places as the plain test desktop (a wide window and a small one), dressed to be looked at.
pub fn desktop(wall: &Image, w: i32, h: i32, scale: f32) -> ImageRef {
    let mut s = Surface::default();
    s.create(w, h);
    let px = |v: f32| (v * scale) as i32;
    s.begin(None);
    // the wallpaper fills the screen, cut at the sides rather than squeezed
    let k = (w as f32 / wall.w as f32).max(h as f32 / wall.h as f32);
    let (ww, wh) = ((wall.w as f32 * k) as i32, (wall.h as f32 * k) as i32);
    s.draw_image(wall, &bx((w - ww) / 2, (h - wh) / 2, ww, wh));
    let window = |r: Rect, title: &str| {
        for i in 1..=6 {
            s.fill(&r.grow(px(2.0 * i as f32)).shift(0, px(4.0)), 0x0A000000); // a soft shadow
        }
        s.fill(&r, 0xFF17181C);
        s.fill(&rect(r.left, r.top, r.right, r.top + px(36.0)), 0xFF1F2026);
        for (i, dot) in [0xFFFF5F57u32, 0xFFFEBC2E, 0xFF28C840].iter().enumerate() {
            s.fill(&bx(r.left + px(14.0 + 18.0 * i as f32), r.top + px(13.0), px(10.0), px(10.0)), *dot);
        }
        s.say(title, &rect(r.left + px(76.0), r.top, r.right, r.top + px(36.0)), 13.0 * scale, 0xFFB8B9C0, Align::Left);
        s.frame(&r, 0xFF2C2D35, 1);
    };
    let (a, b) = (bx(px(140.0), px(90.0), px(860.0), px(520.0)), bx(px(1060.0), px(260.0), px(380.0), px(380.0)));
    // A mockup, when there is one, is what the window shows: tests/mockups/wide.jpg or .png and small.jpg or .png,
    // with the window's name in title-wide.txt and title-small.txt. It fills everything under the title bar.
    let mockup = |name: &str| ["jpg", "png"].iter().find_map(|kind| load_image_file(&format!("tests\\mockups\\{name}.{kind}"), None));
    let title = |name: &str, or: &str| std::fs::read_to_string(format!("tests\\mockups\\title-{name}.txt")).map_or(or.to_string(), |t| t.trim().to_string());
    let (wide, small) = (mockup("wide"), mockup("small"));
    if let (Some(wide), Some(small)) = (&wide, &small) {
        window(a, &title("wide", "DUNE"));
        s.draw_image(wide, &rect(a.left + 1, a.top + px(36.0), a.right - 1, a.bottom - 1));
        if !*ALONE.get() {
            window(b, &title("small", "DUNE"));
            s.draw_image(small, &rect(b.left + 1, b.top + px(36.0), b.right - 1, b.bottom - 1));
        }
        s.end();
        return ImageRef::new(s.to_image());
    }
    window(a, "Quarterly report");
    s.say("Revenue grew in every region", &bx(a.left + px(32.0), a.top + px(56.0), px(700.0), px(44.0)), 26.0 * scale, 0xFFF2F2EE, Align::Left);
    let lines = ["North sold 1,204 units, up from 988 in spring.", "Send invoices to billing@example.com before Friday.", "Online orders passed the shops for the first time.", "المبيعات ارتفعت في كل منطقة"];
    for (i, line) in lines.iter().enumerate() {
        s.say(line, &bx(a.left + px(32.0), a.top + px(110.0 + 34.0 * i as f32), px(560.0), px(30.0)), 15.0 * scale, 0xFFA9AAB2, Align::Left);
    }
    let bars = [90, 130, 110, 170, 150, 200];
    for (i, bar) in bars.iter().enumerate() {
        s.fill(&bx(a.left + px(32.0 + 74.0 * i as f32), a.bottom - px(24.0 + *bar as f32), px(52.0), px(*bar as f32)), if i == 5 { 0xFF6EE81C } else { 0xFF2F4A2A });
    }
    // a side card in the report
    let card = bx(a.left + px(560.0), a.top + px(300.0), px(260.0), px(180.0));
    s.fill(&card, 0xFF1F2026);
    s.frame(&card, 0xFF2C2D35, 1);
    s.say("Best month", &bx(card.left + px(20.0), card.top + px(16.0), px(220.0), px(24.0)), 13.0 * scale, 0xFFA9AAB2, Align::Left);
    s.say("+38%", &bx(card.left + px(20.0), card.top + px(48.0), px(220.0), px(60.0)), 44.0 * scale, 0xFF6EE81C, Align::Left);
    s.say("against last year", &bx(card.left + px(20.0), card.top + px(120.0), px(220.0), px(24.0)), 13.0 * scale, 0xFFA9AAB2, Align::Left);
    window(b, "Design brief");
    s.say("New cover", &bx(b.left + px(20.0), b.top + px(52.0), px(340.0), px(34.0)), 20.0 * scale, 0xFFF2F2EE, Align::Left);
    for (i, colour) in [0xFFD97757u32, 0xFF6EE81C, 0xFF2F6FED, 0xFFFFD400, 0xFFF2F2EE].iter().enumerate() {
        s.fill(&bx(b.left + px(20.0 + 68.0 * i as f32), b.top + px(104.0), px(56.0), px(56.0)), *colour);
    }
    for (i, line) in ["Bold title, one picture, much air", "Two colours at most", "Ready for print by Thursday"].iter().enumerate() {
        s.fill(&bx(b.left + px(20.0), b.top + px(196.0 + 40.0 * i as f32), px(8.0), px(8.0)), 0xFF6EE81C);
        s.say(line, &bx(b.left + px(40.0), b.top + px(184.0 + 40.0 * i as f32), px(320.0), px(30.0)), 14.0 * scale, 0xFFA9AAB2, Align::Left);
    }
    s.end();
    ImageRef::new(s.to_image())
}

/// Only the wide window is on the desktop: for the pictures of the menu, which would cover the small one.
static ALONE: Ui<bool> = Ui::new(false);

/// A place in the wide mockup, as a place on the screen: the window's body begins at 281, 252.
fn at(x: i32, y: i32) -> Point {
    point(281 + x, 252 + y)
}

/// A window of Snipt's, drawn by itself, put on the desktop where it would be.
fn on_desktop(desk: &Image, piece: &Surface, at: Point, name: &str) {
    let mut s = Surface::default();
    s.create(desk.w, desk.h);
    s.begin(None);
    s.draw_image(desk, &bx(0, 0, desk.w, desk.h));
    let image = piece.to_image();
    s.draw_image(&image, &bx(at.x, at.y, image.w, image.h));
    s.end();
    shot(&s, name);
    shot_image(&piece.to_image(), &format!("{name}-alone"));
}

pub fn showcase(folder: &str, wallpaper: &str) -> i32 {
    use snipt::recordbar::{RecordBar, Stage as BarStage};
    *SHOTS.get() = folder.to_string();
    *AS_JPG.get() = true;
    _ = std::fs::create_dir_all(folder);
    let Some(wall) = load_image_file(wallpaper, None) else {
        println!("no wallpaper at {wallpaper}");
        return 1;
    };
    test_settings();
    *WALL.get() = Some(wall);
    let desk = crate::desktop(W, H, K);
    *snipt::glass::STAGE.lock().unwrap() = Some((*desk).clone());
    let screen = Screen { bounds: bx(0, 0, W, H), work: bx(0, 0, W, H - px(48.0)), scale: K, primary: true };
    settings().folder = "C:\\Users\\You\\Pictures\\Snipt".to_string();
    settings().copy_right_away = false;
    for (set, glass) in [("glass", true), ("dark", false)] {
        (settings().dark, settings().glass, settings().arabic) = (true, glass, false);
        let name = |n: &str| format!("{set}-{n}");
        // the menu: closed, with its settings, in Arabic; behind it only the wide window, so nothing is half covered
        *ALONE.get() = true;
        let solo = crate::desktop(W, H, K);
        *ALONE.get() = false;
        *snipt::glass::STAGE.lock().unwrap() = Some((*solo).clone());
        for (n, open, arabic) in [("widget", false, false), ("widget-settings", true, false), ("widget-arabic", false, true)] {
            settings().arabic = arabic;
            let mut menu = snipt::widget::Widget::new(screen);
            menu.scale = K;
            menu.open = open;
            menu.hot = if open { snipt::widget::NONE } else { snipt::widget::TILE_FIRST };
            menu.render();
            let place = snipt::widget::place_at_home(&menu.home, Size { w: menu.back.w, h: menu.back.h }, &screen);
            on_desktop(&solo, &menu.back, point(place.left, place.top), &name(n));
        }
        *snipt::glass::STAGE.lock().unwrap() = Some((*desk).clone());
        settings().arabic = false;
        {
            // pointing at a window, then at a panel inside it
            let mut rig = Rig::sized(Mode::Area, K, W, H);
            rig.overlay.hint = true;
            rig.overlay.drag(point(px(420.0), px(200.0)), false);
            rig.picture(&name("point-window"));
            let card = rect(at(744, 70).x, at(744, 70).y, at(1646, 630).x, at(1646, 630).y);
            let parts = vec![part(FOLDER, bx(px(142.0), px(92.0), px(856.0), px(516.0)), true, false), part(FOLDER, card, true, false)];
            rig.overlay.learn(parts, point(0, 0));
            rig.overlay.drag(point(card.left + 300, card.top + 200), false);
            rig.picture(&name("point-panel"));
        }
        {
            // a selection, marked up: a box round the pre-orders card, a label, an arrow to the number
            let mut rig = Rig::sized(Mode::Area, K, W, H);
            rig.drag_from(point(290, 190), point(1990, 1210));
            tap(&mut rig.overlay, 'R');
            rig.drag_from(at(60, 678), at(684, 906));
            tap(&mut rig.overlay, 'T');
            click(&mut rig.overlay, at(330, 600).x, at(330, 600).y);
            for c in "Best week yet".encode_utf16() {
                rig.overlay.type_char(c);
            }
            rig.overlay.key_down(ESC, false, false);
            tap(&mut rig.overlay, 'A');
            rig.drag_from(at(400, 660), at(300, 770));
            rig.overlay.drag(point(2600, 1500), false);
            rig.picture(&name("markup"));
        }
        {
            // private text blurred
            let mut rig = Rig::sized(Mode::Area, K, W, H);
            let ticket: Rc<RefCell<i32>> = Rc::default();
            let theirs = ticket.clone();
            rig.overlay.on_hide = Some(Box::new(move |_, t| *theirs.borrow_mut() = t));
            let from = point(290, 190);
            rig.drag_from(from, point(1990, 1210));
            rig.overlay.key_down('X' as u32, false, false);
            let number = *ticket.borrow();
            rig.overlay.hide(&PrivateAreas { missing: false, ticket: number, areas: vec![rect(at(168, 474).x - from.x, at(168, 474).y - from.y, at(536, 512).x - from.x, at(536, 512).y - from.y)] });
            rig.overlay.drag(point(2600, 1500), false);
            rig.picture(&name("private"));
        }
        {
            // two backgrounds
            let mut rig = Rig::sized(Mode::Area, K, W, H);
            rig.drag_from(at(744, 70), at(1646, 630));
            tap(&mut rig.overlay, 'F');
            rig.picture(&name("background-1"));
            tap(&mut rig.overlay, '4');
            rig.picture(&name("background-2"));
        }
        {
            // a whole page, and a video about to be filmed
            let mut page = Rig::sized(Mode::LongPage, K, W, H);
            page.overlay.hint = true;
            page.overlay.drag(point(px(420.0), px(330.0)), false);
            page.picture(&name("whole-page"));
            let mut film = Rig::sized(Mode::Video, K, W, H);
            film.drag_from(point(px(140.0), px(90.0)), point(px(1000.0), px(610.0)));
            film.picture(&name("video-area"));
        }
        {
            // the bar while recording
            let mut bar = RecordBar::default();
            bar.area = bx(px(140.0), px(90.0), px(860.0), px(520.0));
            (bar.lines, bar.stage, bar.on, bar.sound) = (1080, BarStage::Recording, [true, true], true);
            bar.fit_to(W - px(100.0), K);
            bar.seconds = 72;
            bar.render();
            on_desktop(&desk, &bar.back, point((W - bar.back.w) / 2, px(640.0)), &name("recording"));
        }
        {
            // the note after a capture
            let mut t = snipt::popups::Toast::default();
            t.scale = K;
            t.note = snipt::popups::Note { kind: snipt::popups::ToastKind::Done, title: l(S::Copied).to_string(), text: "860 \u{00D7} 520".to_string(), image: crop(&desk, bx(px(140.0), px(90.0), px(860.0), px(520.0))).map(ImageRef::new), ..Default::default() };
            t.render();
            on_desktop(&desk, &t.back, point(W - t.back.w - px(24.0), H - px(48.0) - t.back.h - px(24.0)), &name("note"));
        }
        recent(&desk, &screen, &name("recent"));
    }
    0
}

fn shot_image(image: &Image, name: &str) {
    _ = std::fs::write(format!("{}\\{name}.png", SHOTS.get()), snipt::output::encode(image, false));
}

/// Recent: a handful of captures of the desktop, as the history keeps them.
fn recent(desk: &Image, screen: &Screen, name: &str) {
    use snipt::history::*;
    use snipt::output::*;
    let cuts = [bx(140, 90, 860, 520), bx(1060, 260, 380, 380), bx(700, 390, 260, 180), bx(160, 300, 500, 300), bx(0, 0, 1600, 900), bx(1080, 300, 340, 200), bx(140, 90, 430, 260), bx(600, 90, 400, 300), bx(300, 150, 600, 400)];
    for (i, cut) in cuts.iter().enumerate() {
        if let Some(piece) = crop(desk, bx(px(cut.left as f32), px(cut.top as f32), px(cut.w() as f32), px(cut.h() as f32))) {
            remember(&piece, Some(&sharing_tests::at_time(30 + i as u16, 9)));
        }
    }
    let list = recent_snips();
    if list.is_empty() {
        println!("no history to show");
        return;
    }
    let mut h = History::new(*screen);
    h.scale = K;
    h.load(list.into_iter().take(12).collect());
    for i in 0..h.snips.len() {
        h.thumbs[i] = load_image_file(&h.snips[i].path, Some((360, 234))).and_then(|t| {
            let k = 120.0 / 78.0;
            let w = t.w.min((t.h as f64 * k) as i32);
            let mut cut = crop(&t, bx((t.w - w) / 2, 0, w, t.h.min((w as f64 / k) as i32)))?;
            cut.px.iter_mut().for_each(|p| *p |= 0xFF000000);
            Some(ImageRef::new(cut))
        });
    }
    h.render();
    on_desktop(desk, &h.back, point((screen.work.right - h.back.w) / 2, (screen.work.bottom - h.back.h) / 2), name);
}
