//! Backgrounds, history, dragging out, GIFs, QR codes, and hiding what should not be shared.
use crate::*;
use snipt::backdrop::*;
use snipt::ocr::PrivateAreas;
use snipt::private::private_spans;
use snipt::qr::read_codes;

pub fn test_folder() -> String {
    use windows::Win32::Storage::FileSystem::{GetLongPathNameW, GetTempPathW};
    let (mut temporary, mut spelled) = ([0u16; 262], [0u16; 1024]);
    unsafe {
        GetTempPathW(Some(&mut temporary));
        GetLongPathNameW(windows::core::PCWSTR(temporary.as_ptr()), Some(&mut spelled));
    }
    format!("{}Snipt-test-{}", text(&spelled), std::process::id())
}

// ---------------------------------------------------------------- QR codes, made by another program

const CODES: [(i32, &str, &str); 3] = [
    (21, "https:", "fe03fc10506e88bb74c5dba9aec11d07faafe01c0033ae83ac0bd0d6f6f100a0ffcc806c03fb32104dbdba06bdd698aea64904131fe06e0"),
    (
        45,
        "https://example.com/7Q?q=IeGooegCI6MSKOeC-ciOs-GwyO02e66WlCceM8k6g",
        concat!(
            "fed12c6a8bfc15301a2a906e92f4db14bb74a93d1ab5dba011ffebaec12c144ae107faaaaaaaafe0012910470043dd1fe44c1a8edb49fbf51d99f148dd947aaa1e9710fea9242cfb048ce2",
            "6829c664de7c23766acd3df2eab2cddf53db21743b8953bfa86e73db5d59917251506d27d39bfd73fd62fa7c7e2c5dd44d2a17ab58ea8f1abd10171e4fed3fc6bf9fc420af7cbb42a80f1a",
            "6c3c027a5967f26f6915e1625966e50569a2a7ff23c1a628320c3555143ebf979345219cac001cb13c42da6f72ce7cf0b80044cbe9ad54facdfe80699c4bbc57fa1cea236b504b27145b1d",
            "ba086f872f85d20342940d2e8aa9a6b3ab05f3850aa84fe4c9a093670"
        ),
    ),
    (
        33,
        "السلام عليكم https://kashkool.example/ar",
        concat!(
            "fe09843fc172e7106e86662bb742aa65dbac4452ec10822d07faaaaafe00f95200aa373e8906d44b2cee893497692a22b75c6f01ce67e64a872e0cb82bd96802c6926ab861dc00966d87e1",
            "b9ae55f6b8fcaad6626b5230854f4722fb468854e019a7b196594af8807a4a44ff88b42ab04672d15bafa1fff5d2a86776eaf0860b04de9362fe8451818"
        ),
    ),
];

/// Drawn with a dot this many pixels wide, turned, seen at an angle, in any two colours
pub fn draw_code(which: usize, dot: f32, degrees: f32, lean: f32, dark: Argb, light: Argb) -> Image {
    let (size, _, modules) = CODES[which];
    let modules = modules.as_bytes();
    let at = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= size || y >= size {
            return false;
        }
        let bit = (y * size + x) as usize;
        let c = modules[bit / 4];
        ((if c <= b'9' { c - b'0' } else { c - b'a' + 10 }) >> (3 - bit % 4) & 1) != 0
    };
    let whole = size as f32 * dot;
    let reach = whole * 0.75 + 4.0 * dot;
    let mut image = Image::new((2.0 * reach) as i32, (2.0 * reach) as i32);
    let turn = degrees * 3.14159265 / 180.0;
    let (c, s) = (turn.cos(), turn.sin());
    for y in 0..image.h {
        for x in 0..image.w {
            let mut covered = 0u32;
            for k in 0..9 {
                // smooth edges, like anything a browser scales
                let (mut u, mut v) = (x as f32 + ((k % 3) as f32 + 0.5) / 3.0 - reach, y as f32 + ((k / 3) as f32 + 0.5) / 3.0 - reach);
                let depth = 1.0 + lean * v / whole;
                u *= depth;
                v *= depth;
                let (a, b) = ((u * c + v * s) / dot + size as f32 / 2.0, (-u * s + v * c) / dot + size as f32 / 2.0);
                covered += at(a.floor() as i32, b.floor() as i32) as u32;
            }
            let mut p = 0xFF000000;
            for shift in [0, 8, 16] {
                p |= (((dark >> shift & 255) * covered + (light >> shift & 255) * (9 - covered)) / 9) << shift;
            }
            image.set(x, y, p);
        }
    }
    image
}

fn test_codes() {
    let reads = |image: &Image, which: usize| {
        let found = read_codes(image);
        let right = found.len() == 1 && found[0] == CODES[which].1;
        if !right {
            println!("  code {which}: {} found", found.len());
        }
        right
    };
    for which in 0..3 {
        for dot in [2.0, 3.0, 4.5, 8.0] {
            check!(reads(&draw_code(which, dot, 0.0, 0.0, 0xFF000000, 0xFFFFFFFF), which));
        }
        for degrees in [7.0, 45.0, 90.0, 163.0, 270.0] {
            check!(reads(&draw_code(which, 5.0, degrees, 0.0, 0xFF000000, 0xFFFFFFFF), which));
        }
        check!(reads(&draw_code(which, 5.0, 0.0, 0.0, 0xFFE8E8E2, 0xFF171716), which)); // light on dark
        check!(reads(&draw_code(which, 5.0, 0.0, 0.0, 0xFFD97757, 0xFFE6E6E1), which)); // in the brand's colours
        check!(reads(&draw_code(which, 6.0, 12.0, 0.25, 0xFF202020, 0xFFF0F0F0), which)); // a photo of one, from below
    }
    // Two next to each other on a busy page, in reading order
    let mut page = (*desktop(1600, 900, 1.0)).clone();
    let mut left = 180;
    for which in [2, 0] {
        let code = draw_code(which, 4.0, 0.0, 0.0, 0xFF000000, 0xFFFFFFFF);
        for y in 0..code.h {
            page.row_mut(200 + y)[left..left + code.w as usize].copy_from_slice(code.row(y));
        }
        left += 330;
    }
    let both = read_codes(&page);
    check!(both.len() == 2 && both[0] == CODES[2].1 && both[1] == CODES[0].1);
    check!(read_codes(&desktop(1600, 900, 1.0)).is_empty()); // and nothing where there is none
    // A quarter of it scribbled over is still readable at the highest level, and too much is not made up
    let mut hurt = draw_code(0, 8.0, 0.0, 0.0, 0xFF000000, 0xFFFFFFFF);
    let middle = hurt.w / 2;
    for y in middle + 8..middle + 32 {
        for x in middle + 8..middle + 32 {
            hurt.set(x, y, 0xFF000000);
        }
    }
    check!(reads(&hurt, 0));
    for y in middle - 40..middle + 84 {
        for x in middle - 16..middle + 84 {
            hurt.set(x, y, if (x ^ y) & 8 != 0 { 0xFF000000 } else { 0xFFFFFFFF });
        }
    }
    check!(read_codes(&hurt).is_empty());
    use app::is_link;
    check!(is_link("https://example.com/a?b=c") && is_link("HTTP://example.com") && !is_link("file:///C:/Windows/system32/calc.exe") && !is_link("calc.exe"));
    check!(!is_link("javascript:alert(1)") && !is_link("https://example.com\" & calc") && !is_link("see https://example.com") && !is_link("ms-settings:about"));
}

// ---------------------------------------------------------------- e-mail addresses and phone numbers

fn test_private() {
    let lines: [(&str, &[&str]); 46] = [
        ("Send invoices to billing@example.com before Friday.", &["billing@example.com"]),
        ("bartholomew.o'neil+work@mail.northwind-holdings.co.uk", &["bartholomew.o'neil+work@mail.northwind-holdings.co.uk"]),
        ("Email:jo@x.io, or sam@y.org", &["jo@x.io", "sam@y.org"]),
        ("someone @ example.com", &["someone @ example.com"]),
        ("billing\u{00A9}example.com", &["billing\u{00A9}example.com"]),
        ("follow @studio and meet at 5 @ the cafe", &[]),
        ("\u{00A9} 2026 Northwind", &[]),
        ("Call +1 (415) 555-0132 today", &["+1 (415) 555-0132"]),
        ("(415) 555-0132", &["(415) 555-0132"]),
        ("Mobile +965 9912 3456", &["+965 9912 3456"]),
        ("0555123456", &["0555123456"]),
        ("00966 55 512 3456", &["00966 55 512 3456"]),
        ("99123456", &["99123456"]),
        ("99123456 98765432", &["99123456", "98765432"]),
        ("01 23 45 67 89", &["01 23 45 67 89"]),
        ("+44 20 7946 0958 or 555-0199", &["+44 20 7946 0958", "555-0199"]),
        ("هاتف ٠٥٥٥١٢٣٤٥٦", &["٠٥٥٥١٢٣٤٥٦"]),
        ("North sold 1,204 units, up from 988 in spring.", &[]),
        ("Total 12,345,678.90 and $4821.50", &[]),
        ("2026-12-22 at 14.30.05", &[]),
        ("22/12/2026 to 05/01/2027", &[]),
        ("20261222", &[]),
        ("Server 192.168.1.100 is up", &[]),
        ("Version 1.2.0, build 26300", &[]),
        ("1280 \u{00D7} 720", &[]),
        ("12 40 7 183 20", &[]),
        ("Invoice #10482345", &[]),
        ("1204    9881    1532", &[]), // columns of a table, kept apart by where they stand
        ("Card on file: 4242 4242 4242 4242", &["4242 4242 4242 4242"]),
        ("4242-4242-4242-4242", &["4242-4242-4242-4242"]),
        ("4242424242424242, thanks", &["4242424242424242"]),
        ("4242 4242 4242 4243 12/28", &["4242 4242 4242 4243"]), // one digit misread
        ("3782 822463 10005", &["3782 822463 10005"]),
        ("IBAN SA03 8000 0000 6080 1016 7519", &["SA03 8000 0000 6080 1016 7519"]),
        ("SA0380000000608010167519", &["SA0380000000608010167519"]),
        ("GB29 NWBK 6016 1331 9268 19 for DUNE", &["GB29 NWBK 6016 1331 9268 19"]),
        ("هوية ١٠١٢٣٤٥٦٧٨", &["١٠١٢٣٤٥٦٧٨"]),
        ("Card 4111 llll 1I1l 1|11", &["4111 llll 1I1l 1|11"]), // ones that were read as letters
        ("Card 4lll llll llll llll exp 08/29", &["4lll llll llll llll"]),
        ("5OOO 0000 0000 OOO9", &["5OOO 0000 0000 OOO9"]),
        ("I will be ill at 11 or 12", &[]),
        ("Hall 4 lllll OOOO", &[]),
        ("ISO A4 AB12 paper", &[]),
        ("0000000000000000", &[]),
        ("KB5034441 1204 988 1532", &[]),
        ("", &[]),
    ];
    for (line, found) in lines {
        let units = wide(line);
        let units = &units[..units.len() - 1];
        let got: Vec<String> = private_spans(units).iter().map(|s| text(&units[s.from..s.to])).collect();
        if got != found {
            println!("  \"{line}\" gave {got:?}");
        }
        check!(got == found);
    }
}

fn test_hiding() {
    let mut rig = Rig::new(Mode::Area);
    let asked: Rc<RefCell<(i32, i32, Option<ImageRef>)>> = Rc::default();
    let theirs = asked.clone();
    rig.overlay.on_hide = Some(Box::new(move |image, ticket| {
        let mut a = theirs.borrow_mut();
        *a = (a.0 + 1, ticket, Some(image));
    }));
    rig.drag_from(point(160, 130), point(760, 420));
    rig.overlay.key_down('X' as u32, false, false);
    rig.overlay.key_down('X' as u32, false, false); // once is enough
    check!(asked.borrow().0 == 1 && asked.borrow().2.as_ref().is_some_and(|g| g.w == 600 && g.h == 290));
    rig.picture("hide-1-looking");
    let number = || asked.borrow().1;
    rig.overlay.hide(&PrivateAreas { missing: false, ticket: number() - 1, areas: vec![bx(0, 0, 50, 20)] }); // the answer to an older question
    check!(rig.overlay.shapes.is_empty());
    rig.overlay.key_down(0x27, false, false); // moved a little while it was looking: still the right places
    rig.overlay.hide(&PrivateAreas { missing: false, ticket: number(), areas: vec![bx(12, 100, 300, 24), bx(12, 140, 200, 24)] });
    check!(rig.overlay.shapes.len() == 2 && rig.overlay.shapes[0].kind == Tool::Blur && rig.overlay.shapes[0].points[0].x == 172.0 && rig.overlay.shapes[0].points[0].y == 230.0);
    rig.picture("hide-2-hidden");
    rig.overlay.key_down('X' as u32, false, false);
    rig.overlay.hide(&PrivateAreas { missing: false, ticket: number(), areas: vec![bx(11, 100, 300, 24)] }); // covered already
    check!(asked.borrow().0 == 2 && rig.overlay.shapes.len() == 2);
    rig.overlay.key_down('Z' as u32, true, false);
    check!(rig.overlay.shapes.is_empty()); // one step back for all of it
    rig.overlay.key_down('X' as u32, false, false);
    rig.overlay.hide(&PrivateAreas { missing: true, ticket: number(), areas: vec![bx(11, 100, 300, 24)] });
    rig.overlay.key_down('X' as u32, false, false);
    check!(asked.borrow().0 == 4); // it can be asked again

    // the answer comes, and Ctrl+Z is pressed, while an arrow is being drawn: the arrow stays the one under the pointer
    rig.overlay.key_down('A' as u32, false, false);
    rig.overlay.drag(point(300, 300), false);
    rig.overlay.down(point(300, 300));
    rig.overlay.drag(point(350, 320), false);
    rig.overlay.hide(&PrivateAreas { missing: false, ticket: number(), areas: vec![bx(11, 100, 300, 24)] });
    rig.overlay.key_down('Z' as u32, true, false);
    rig.overlay.drag(point(400, 340), false);
    rig.overlay.up(point(400, 340), false);
    let kinds: Vec<Tool> = rig.overlay.shapes.iter().map(|s| s.kind).collect();
    check!(kinds == [Tool::Blur, Tool::Arrow] && rig.overlay.shapes[0].points[1].x == 161.0 + 311.0 && rig.overlay.shapes[1].points[1].x == 400.0);

    // an emoji is one sign for the caret, whatever it is made of
    let words: Vec<u16> = "a👍🏽b👩‍💻".encode_utf16().collect();
    check!(step_over(&words, 1, true) == 5 && step_over(&words, 5, false) == 1 && step_over(&words, 6, true) == words.len() && step_over(&words, words.len(), false) == 6 && step_over(&words, 0, false) == 0);

    // The real thing: words on a picture, found by the reader in Windows
    let answers = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), windows::core::w!("STATIC"), windows::core::w!("answers"), WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap_or_default() };
    let page = crop(&desktop(1600, 900, 1.0), bx(140, 90, 860, 520)).map(ImageRef::new).unwrap();
    let start = ticks();
    snipt::ocr::find_private_async(answers, page, 7);
    let got: Option<Box<PrivateAreas>> = wait_for(snipt::WM_PRIVATE, 15000).map(|(_, l)| unsafe { take(LPARAM(l)) });
    check!(got.as_ref().is_some_and(|g| g.ticket == 7));
    if let Some(got) = got.filter(|g| !g.missing) {
        println!("  found {} private places in {} ms", got.areas.len(), ticks() - start);
        let line = bx(32, 140, 560, 38); // "Send invoices to billing@example.com before Friday."
        check!(got.areas.iter().any(|r| !r.clip(&line).empty() && r.w() > 90 && r.w() < 220 && r.h() < 40 && r.left > 100));

        // a row of ones is easily taken for letters
        let cards = ["Card 4111 1111 1111 1111", "Card 4111 1111 1111 1111 exp 08/29", "Paid with 4111-1111-1111-1111 today", "4111 1111 1111 1111", "5555 5555 5555 4444"];
        for (size, step) in [(15.0, 34), (22.0, 44)] {
            let spot = |i: usize| bx(32, 20 + step * i as i32, 800, step);
            let mut s = Surface::default();
            s.create(860, 40 + step * (2 * cards.len() + 1) as i32);
            s.begin(None);
            s.fill(&bx(0, 0, s.w, s.h), 0xFFFFFFFF);
            for i in 0..=2 * cards.len() {
                s.say(if i % 2 == 1 { cards[i / 2] } else { "Revenue grew in every region, up from spring." }, &spot(i), size, 0xFF444444, Align::Left);
            }
            s.end();
            shot(&s, &format!("ones-{size}"));
            let image = ImageRef::new(s.to_image());
            println!("  ones: {:?}", snipt::ocr::read_text(&image));
            if size == 15.0 {
                trials(&image, spot(1), step);
            }
            let ones = found_in(image).areas;
            for (i, card) in cards.iter().enumerate() {
                let hidden = ones.iter().any(|r| !r.clip(&spot(2 * i + 1)).empty() && r.w() > 100);
                println!("  {card:?} at {size} hidden: {hidden}");
                check!(hidden);
            }
        }

        // the same words far down a long page, past what the reader in Windows takes at once
        let page = crop(&desktop(1600, 900, 1.0), bx(140, 90, 860, 520)).unwrap();
        let mut long = Image::filled(page.w, 21000, 0xFFFFFFFF);
        for y in 0..page.h {
            long.row_mut(20300 + y).copy_from_slice(page.row(y));
        }
        let list = snipt::ocr::pieces(&long, 10000);
        check!(list.len() == 3 && list[0].top == 0 && list[2].bottom == 21000 && list.windows(2).all(|p| p[0].bottom == p[1].top) && list.iter().all(|p| p.h() <= 10000 && p.w() == page.w));
        check!(snipt::ocr::pieces(&page, 10000) == [bx(0, 0, page.w, page.h)]);
        let line = line.shift(0, 20300);
        let start = ticks();
        let far = found_in(ImageRef::new(long.clone()));
        println!("  a long page: {} places in {} ms", far.areas.len(), ticks() - start);
        check!(far.areas.iter().any(|r| !r.clip(&line).empty() && r.w() > 90 && r.w() < 220 && r.h() < 40));

        // and what is drawn that far down is in the finished picture
        let mark = Shape { kind: Tool::Rectangle, colour: 0xFFFF0000, size: 6.0, points: vec![Pt { x: 100.0, y: 20900.0 }, Pt { x: 400.0, y: 20960.0 }], ..Default::default() };
        let done = flatten(&long, bx(0, 0, long.w, long.h), &[mark], 0.0, 0);
        check!(done.as_ref().is_some_and(|d| d.h == 21000 && d.row(20900)[250] == 0xFFFF0000 && d.row(100)[10] == 0xFFFFFFFF));
    }
    unsafe { _ = DestroyWindow(answers) };
}

// ---------------------------------------------------------------- backgrounds

fn test_backdrop() {
    let picture = crop(&desktop(1600, 900, 1.0), bx(140, 90, 860, 520)).unwrap();
    let look = |style, room, shadow, round| Backdrop { style, room, shadow, round };
    for style in 1..=BACKDROPS {
        for room in 0..3 {
            let look = look(style, room, true, false);
            let margin = backdrop_margin(picture.w, picture.h, &look, 1.0);
            let whole = mount(&picture, &look, 1.0, None).unwrap();
            check!(whole.w == picture.w + 2 * margin && whole.h == picture.h + 2 * margin && !whole.alpha);
            check!(crop(&whole, bx(margin, margin, picture.w, picture.h)).is_some_and(|inside| inside.px == picture.px)); // not a pixel of the snip is changed
        }
    }
    {
        // Without a shadow the paper is exactly the site's colours, and the same on both sides
        let plain = mount(&picture, &look(1, 1, false, false), 1.0, None).unwrap();
        check!(plain.at(1, 1) == 0xFFD8D8D3 || plain.at(1, 1) == 0xFFCBCBC6);
        let margin = (plain.w - picture.w) / 2;
        check!(plain.at(3, margin) == 0xFFCBCBC6); // a line meets the edge of the picture
        let shaded = mount(&picture, &look(1, 1, true, true), 1.0, None).unwrap();
        let (under, corner, through) = (shaded.at(shaded.w / 2, margin + picture.h + 6), shaded.at(2, 2), shaded.at(margin, margin));
        check!((under & 255) + 25 < (corner & 255)); // darker right below it than in the far corner
        check!(through != picture.at(0, 0)); // rounded, so the ground shows there
    }
    check!(mount(&crop(&picture, bx(0, 0, 1, 1)).unwrap(), &look(4, 2, true, true), 1.0, None).is_some_and(|m| m.w > 100)); // a single dot is still fine
    {
        // Shrinking keeps the average
        let mut lines = Image::new(64, 64);
        for (i, p) in lines.px.iter_mut().enumerate() {
            *p = if i % 2 != 0 { 0xFFFFFFFF } else { 0xFF000000 };
        }
        let small = shrink_to(&lines, 7, 5);
        check!(small.px.iter().all(|p| ((p & 255) as i32 - 128).abs() < 16 && p >> 24 == 255));
    }

    // On the capture screen
    let s = settings();
    (s.backdrop, s.backdrop_room, s.backdrop_shadow, s.backdrop_round) = (3, 1, true, true);
    let mut rig = Rig::new(Mode::Area);
    let copies: Rc<RefCell<Vec<ImageRef>>> = Rc::default();
    let told = Rc::new(RefCell::new(0));
    let (theirs, counted) = (copies.clone(), told.clone());
    rig.overlay.on_copy = Some(Box::new(move |image| {
        theirs.borrow_mut().push(image);
        true
    }));
    rig.overlay.on_look = Some(Box::new(move |_| *counted.borrow_mut() += 1));
    rig.drag_from(point(160, 130), point(660, 430));
    rig.overlay.autocopy();
    check!(copies.borrow().len() == 1 && copies.borrow()[0].w == 500);
    let press = |rig: &mut Rig, k: char| _ = rig.overlay.key_down(k as u32, false, false);
    press(&mut rig, 'F');
    check!(rig.overlay.mounted && !rig.overlay.copied && *told.borrow() == 1);
    rig.overlay.autocopy();
    let margin = backdrop_margin(500, 300, &rig.overlay.look, 1.0);
    check!(copies.borrow().len() == 2 && copies.borrow()[1].w == 500 + 2 * margin && copies.borrow()[1].h == 300 + 2 * margin);
    rig.picture("backdrop-1-orange");
    press(&mut rig, '1');
    rig.overlay.wheel(1);
    check!(rig.overlay.look.style == 1 && rig.overlay.look.room == 2 && *told.borrow() == 3);
    rig.picture("backdrop-2-paper");
    rig.drag_from(point(300, 250), point(420, 300)); // nothing to drag or draw while it is on show
    check!(rig.overlay.selection.left == 160 && rig.overlay.selection.right == 660 && rig.overlay.shapes.is_empty());
    press(&mut rig, 'A'); // back to marking up, and it stays on
    check!(rig.overlay.mounted);
    rig.drag_from(point(300, 250), point(420, 300));
    check!(rig.overlay.shapes.len() == 1);
    rig.picture("backdrop-3-still-on");
    press(&mut rig, 'F');
    press(&mut rig, '4');
    rig.picture("backdrop-4-dawn");
    press(&mut rig, '5');
    rig.picture("backdrop-5-sea");
    press(&mut rig, '6');
    rig.picture("backdrop-6-own");
    press(&mut rig, '2');
    press(&mut rig, 'S');
    press(&mut rig, 'C');
    check!(!rig.overlay.look.shadow && !rig.overlay.look.round && rig.finish() == Finish::Cancel && rig.count() == 0); // S and C are not Save and Copy
    rig.picture("backdrop-7-ink");
    press(&mut rig, 'F');
    check!(!rig.overlay.mounted);
    press(&mut rig, 'F');
    rig.overlay.key_down(0x0D, false, false);
    check!(rig.finish() == Finish::Copy && rig.result().is_some_and(|r| r.w == 500 + 2 * backdrop_margin(500, 300, &rig.overlay.look, 1.0)));

    {
        // The whole screen: there is no room around it, so it is shown smaller, and copied in full
        settings().backdrop = 5;
        let mut full = Rig::new(Mode::Area);
        full.overlay.take_screen();
        press(&mut full, 'F');
        full.picture("backdrop-8-full-screen");
        for item in &full.overlay.items {
            check!(item.r.left >= 0 && item.r.top >= 0 && item.r.right <= 1600 && item.r.bottom <= 900);
        }
        full.overlay.key_down('C' as u32, true, false);
        check!(full.result().is_some_and(|r| r.w == 1600 + 2 * backdrop_margin(1600, 900, &full.overlay.look, 1.0)));
    }
    for arabic in [false, true] {
        // narrow, upright, 150%, dark
        (settings().arabic, settings().dark) = (arabic, true);
        let mut narrow = Rig::sized(Mode::Area, 1.5, 1080, 1920);
        narrow.drag_from(point(100, 700), point(900, 1100));
        press(&mut narrow, 'F');
        narrow.picture(if arabic { "backdrop-10-narrow-arabic" } else { "backdrop-9-narrow" });
        for item in &narrow.overlay.items {
            check!(item.r.left >= 0 && item.r.right <= 1080 && item.r.bottom <= 1920);
        }
    }
    (settings().arabic, settings().dark) = (false, false);
}

// ---------------------------------------------------------------- an earlier snip, back in the tools

fn test_editing() {
    let got: Rc<RefCell<(Finish, Option<ImageRef>, i32)>> = Rc::new(RefCell::new((Finish::Cancel, None, 0)));
    let open = || {
        let theirs = got.clone();
        let mut overlay = Box::new(Overlay::new(Mode::Area, Box::new(move |f, i, _, _| {
            let mut g = theirs.borrow_mut();
            *g = (f, i, g.2 + 1);
        })));
        let screens = [Screen { bounds: bx(-1600, 0, 1600, 900), work: bx(-1600, 0, 1600, 852), scale: 1.0, primary: true }];
        overlay.load_picture(desktop(1600, 900, 1.0), &screens, bx(-1300, 200, 600, 300), ALL_CORNERS, point(-1000, 300));
        overlay
    };
    let drag = |o: &mut Overlay, a: Point, b: Point| {
        o.drag(a, false);
        o.down(a);
        o.drag(point((a.x + b.x) / 2, (a.y + b.y) / 2), false);
        o.drag(b, false);
        o.up(b, false);
    };
    let place = bx(300, 200, 600, 300);
    {
        let mut o = open();
        o.on_copy = Some(Box::new(|_| true));
        check!(o.stage == Stage::Ready && o.selection == place);
        o.drag(point(400, 300), false);
        check!(o.items.iter().all(|i| i.name != S::LongPage));
        o.render(&bx(0, 0, 1600, 900));
        shot(&o.back, "edit-1");
        drag(&mut o, point(300, 350), point(100, 350)); // it cannot grow past its own edge
        check!(o.selection == place);
        drag(&mut o, point(900, 500), point(800, 400));
        let smaller = bx(300, 200, 500, 200);
        check!(o.selection == smaller);
        o.key_down(0x25, false, true);
        check!(o.selection == smaller);
        o.key_down('A' as u32, true, false);
        check!(o.selection == place);
        o.complete(Finish::Copy);
        let g = got.borrow();
        check!(g.0 == Finish::Copy && g.1.as_ref().is_some_and(|r| r.w == 600 && r.h == 300 && r.alpha && r.at(0, 0) >> 24 < 64));
    }
    {
        let mut o = open();
        drag(&mut o, point(100, 100), point(200, 150)); // beside it: nothing
        check!(o.selection == place && o.stage == Stage::Ready);
        o.key_down('R' as u32, false, false);
        drag(&mut o, point(400, 300), point(500, 400));
        check!(o.shapes.len() == 1);
        o.key_down('L' as u32, true, false); // no whole page from a picture
        check!(got.borrow().2 == 1);
        o.right_click();
        o.key_down('Z' as u32, true, false);
        o.right_click(); // like Esc
        check!(got.borrow().2 == 2 && got.borrow().0 == Finish::Cancel);
    }
}

// ---------------------------------------------------------------- history

fn at_time(minute: u16, hour: u16) -> SYSTEMTIME {
    SYSTEMTIME { wYear: 2026, wMonth: 12, wDayOfWeek: 2, wDay: 22, wHour: hour, wMinute: minute, wSecond: if hour == 9 { 7 } else { 0 }, wMilliseconds: 0 }
}

fn test_history() {
    use snipt::history::*;
    use snipt::output::*;
    settings().folder = format!("{}\\mine", test_folder());
    settings().history_from = 0;
    let before = recent_snips().len();
    let mut picture = crop(&desktop(1600, 900, 1.0), bx(140, 90, 860, 520)).unwrap();
    round_corners(&mut picture, 8.0, ALL_CORNERS);
    for i in 0..14 {
        settings().jpg = i % 5 == 4;
        if i % 3 != 0 {
            remember(&picture, Some(&at_time(i as u16, 9)));
        } else {
            remember(&crop(&picture, bx(20 * i, 0, if i == 9 { 90 } else { 300 }, 400)).unwrap(), Some(&at_time(i as u16, 9)));
        }
    }
    settings().jpg = false;
    remember(&picture, Some(&at_time(13, 9))); // the same capture again is not another snip
    let folder = settings().folder.clone();
    _ = std::fs::create_dir_all(&folder);
    _ = std::fs::write(format!("{folder}\\Snipt 2026-12-22 at 09.05.30.mp4"), [1, 2, 3]);
    _ = std::fs::write(format!("{folder}\\Snipt 2026-12-22 at 09.06.30.png"), [1, 2, 3]); // saved pictures are listed from the other folder
    _ = std::fs::write(format!("{folder}\\Holiday.mp4"), [1, 2, 3]);
    let list = recent_snips();
    check!(list.len() == before + 15);
    if list.len() < 15 {
        return;
    }
    check!(list.windows(2).all(|pair| pair[0].name >= pair[1].name));
    let first = list.iter().position(|s| s.name.contains("2026-12-22 at 09.13")).unwrap_or(list.len());
    check!(first + 14 < list.len() && list[first].taken.wHour == 9 && list[first].taken.wMinute == 13);
    if first + 14 >= list.len() {
        return;
    }
    check!(list.iter().filter(|s| s.saved).count() == 1);
    let back = load_image_file(&list[first].path, None);
    check!(back.as_ref().is_some_and(|b| b.w == picture.w && b.h == picture.h && b.alpha));
    check!(back.is_some_and(|b| b.px == picture.px)); // exactly as it was, see-through corners included
    check!(load_image_file(&list[first].path, Some((120, 78))).is_some_and(|little| little.w >= 120 && little.h >= 78 && little.w < 140));
    check!(load_image_file(&format!("{folder}\\Holiday.mp4"), None).is_none() && load_image_file("C:\\nowhere\\at all.png", None).is_none());

    for look in 0..4 {
        settings().arabic = look == 1;
        settings().dark = look == 2;
        let mut h = History::new(Screen { bounds: bx(0, 0, 1920, 1080), work: bx(0, 0, 1920, if look == 3 { 380 } else { 1032 }), scale: 1.0, primary: true });
        h.scale = if look == 2 { 1.5 } else { 1.0 };
        h.load(list[first..].to_vec());
        for i in 0..h.snips.len() {
            if h.snips[i].saved {
                continue;
            }
            // what the other thread does
            h.thumbs[i] = load_image_file(&h.snips[i].path, Some((180, 117))).and_then(|t| {
                let k = 120.0 / 78.0;
                let w = t.w.min((t.h as f64 * k) as i32);
                let mut cut = crop(&t, bx((t.w - w) / 2, 0, w, t.h.min((w as f64 / k) as i32)))?;
                cut.px.iter_mut().for_each(|p| *p |= 0xFF000000);
                Some(ImageRef::new(cut))
            });
        }
        h.hot = if look == 3 { id_of(2, 0) } else { id_of(4, DO_EDIT) };
        h.focus = if look == 1 { id_of(1, 0) } else { NONE };
        h.render();
        shot(&h.back, ["history-1", "history-2-arabic", "history-3-dark-150", "history-4-low-screen"][look]);
        if look == 0 {
            // the same in every style
            let before = snipt::style::own().look.clone();
            for (style, dark) in snipt::kit::STYLES.iter().flat_map(|s| [(s, true), (s, false)]) {
                (snipt::style::own().look, settings().dark) = (style.name.to_string(), dark);
                h.glass = None;
                h.render();
                shot(&h.back, &format!("each-{}-{}-history", style.name.to_lowercase().replace(' ', "-"), if dark { "dark" } else { "light" }));
            }
            // Clear over a page of words
            for (kind, name) in [(2, "bright"), (1, "dark")] {
                snipt::glass::PRETEND.store(kind, std::sync::atomic::Ordering::Relaxed);
                for dark in [true, false] {
                    (snipt::style::own().look, settings().dark) = ("Clear".to_string(), dark);
                    h.glass = None;
                    h.render();
                    shot(&h.back, &format!("clear-{}-over-{name}-history", if dark { "dark" } else { "light" }));
                }
            }
            snipt::glass::PRETEND.store(0, std::sync::atomic::Ordering::Relaxed);
            (snipt::style::own().look, settings().dark) = (before, false);
            h.glass = None;
            h.render();
        }
        for z in &h.zones {
            check!(z.0.left >= 0 && z.0.right <= h.back.w && z.0.bottom <= h.back.h);
        }
        check!(h.back.h <= h.screen.work.h());
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        h.key_down(VK_END);
        check!(h.focus == id_of(h.snips.len() as i32 - 1, 0) && h.first == (h.snips.len() as i32 + 2) / 3 - h.shown_rows());
        h.key_down(VK_HOME);
        check!(h.focus == id_of(0, 0) && h.first == 0);
        h.key_down(VK_DOWN);
        check!(h.focus == id_of(3, 0));
        // Tab goes past the last picture to Clear and Close, and round to the first one, which comes back into sight
        h.key_down(VK_END);
        let mut stops = Vec::new();
        for _ in 0..3 {
            h.key_down(VK_TAB);
            stops.push(h.focus);
        }
        check!(stops == [snipt::history::CLEAR, snipt::history::CLOSE, id_of(0, 0)] && h.first == 0);
        check!(h.parts().iter().filter(|p| p.focus).count() == 1 && h.parts().iter().all(|p| !p.name.is_empty()));
    }
    (settings().arabic, settings().dark) = (false, false);
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        let mut h = History::new(Screen { bounds: bx(0, 0, 1920, 1080), work: bx(0, 0, 1920, 1032), scale: 1.0, primary: true });
        h.load(Vec::new());
        h.render();
        shot(&h.back, "history-5-empty");
        h.key_down(VK_TAB);
        check!(h.focus == snipt::history::CLOSE);
        h.key_down(VK_DOWN);
        h.key_down(VK_RETURN);
    }
    forget_snips();
    check!(recent_snips().is_empty());
    check!(exists(&format!("{folder}\\Snipt 2026-12-22 at 09.05.30.mp4"))); // the user's own files are never deleted
    _ = std::fs::write(format!("{folder}\\Snipt 2026-12-22 at 09.07.30.gif"), [1]);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    _ = std::fs::write(format!("{folder}\\Snipt 2026-12-22 at 09.08.30.mp4"), [1]);
    check!(!recent_snips().is_empty()); // and what comes after is listed again
}

// ---------------------------------------------------------------- dragging out

use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::*;
use windows::core::{PCWSTR, w};

/// The one file a drag or a paste carries.
unsafe fn file_in(object: &IDataObject) -> Option<String> {
    unsafe {
        let files = FORMATETC { cfFormat: 15, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let mut medium = object.GetData(&files).ok()?;
        let drop = HDROP(medium.u.hGlobal.0);
        let mut path = [0u16; 260];
        let one = DragQueryFileW(drop, 0xFFFFFFFF, None) == 1 && DragQueryFileW(drop, 0, Some(&mut path)) != 0;
        ReleaseStgMedium(&mut medium);
        one.then(|| text(&path))
    }
}

fn test_dragging() {
    snipt::output::remember(&desktop(320, 200, 1.0), Some(&at_time(0, 11)));
    let name = "Snipt 2026-12-22 at 11.00.00.png";
    let (file, target) = (format!("{}\\{name}", test_folder()), format!("{}\\dropped here", test_folder()));
    check!(snipt::drag::file_to_drag("C:\\nowhere\\at all.png").is_none());
    unsafe {
        _ = OleInitialize(None);
        let object = snipt::drag::file_to_drag(&file);
        check!(object.is_some());
        if let Some(object) = object {
            check!(file_in(&object).as_deref() == Some(file.as_str()));
            // Dropped on a real folder, the way File Explorer takes it
            _ = std::fs::create_dir_all(&target);
            let drop = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide(&target).as_ptr()), None).and_then(|folder| folder.BindToHandler::<_, IDropTarget>(None, &BHID_SFUIObject));
            check!(drop.is_ok());
            if let Ok(drop) = drop {
                let mut effect = DROPEFFECT_COPY; // all that is on offer, so the original stays
                check!(drop.DragEnter(&object, MODIFIERKEYS_FLAGS(1), POINTL::default(), &mut effect).is_ok() && effect == DROPEFFECT_COPY);
                effect = DROPEFFECT_COPY;
                check!(drop.Drop(&object, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut effect).is_ok());
                let there = format!("{target}\\{name}");
                for _ in 0..60 {
                    if exists(&there) {
                        break;
                    }
                    settle(50);
                }
                check!(snipt::output::load_image_file(&there, None).is_some_and(|i| i.w == 320));
                check!(exists(&file));
            }
        }
        OleUninitialize();
    }
}

/// The whole gesture, from pressing the button on the note to letting go over another program. It happens on a desktop of its
/// own that is never shown, so neither the real pointer nor any real window is involved.
#[derive(Default)]
struct Caught {
    entered: i32,
    dropped: i32,
    got: String,
}

#[windows::core::implement(IDropTarget)]
struct Catcher(std::sync::Arc<std::sync::Mutex<Caught>>);

impl IDropTarget_Impl for Catcher_Impl {
    fn DragEnter(&self, _: windows::core::Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.0.lock().unwrap().entered += 1;
        unsafe { *effect &= DROPEFFECT_COPY };
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        unsafe { *effect &= DROPEFFECT_COPY };
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn Drop(&self, object: windows::core::Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        let mut caught = self.0.lock().unwrap();
        caught.dropped += 1;
        caught.got = object.as_ref().and_then(|o| unsafe { file_in(o) }).unwrap_or_default();
        unsafe { *effect &= DROPEFFECT_COPY };
        Ok(())
    }
}

fn text_of(window: HWND) -> String {
    let mut said = [0u16; 200];
    let length = unsafe { GetWindowTextW(window, &mut said) };
    text(&said[..length as usize])
}

fn whole_drag() {
    use snipt::popups::*;
    use windows::Win32::System::StationsAndDesktops::*;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::SetKeyboardState;
    unsafe {
        let name = wide(&format!("snipt-drag-{}", std::process::id()));
        let desk = CreateDesktopW(PCWSTR(name.as_ptr()), PCWSTR::null(), None, DESKTOP_CONTROL_FLAGS(0), 0x10000000, None);
        let Some(desk) = desk.ok().filter(|d| SetThreadDesktop(*d).is_ok()) else {
            println!("  drag test skipped: no private desktop");
            return;
        };
        _ = OleInitialize(None);
        let file = format!("{}\\Snipt 2026-12-22 at 11.00.00.png", test_folder());
        let caught = std::sync::Arc::new(std::sync::Mutex::new(Caught::default()));
        let catcher: IDropTarget = Catcher(caught.clone()).into();
        // everywhere, so it is under the pointer wherever that is
        unsafe extern "system" fn plain(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(window, message, w, l) }
        }
        let class = WNDCLASSW { lpfnWndProc: Some(plain), lpszClassName: w!("SniptTestWall"), ..Default::default() };
        RegisterClassW(&class);
        let wall = CreateWindowExW(WS_EX_NOACTIVATE, class.lpszClassName, w!("other program"), WS_POPUP, -16000, -16000, 32000, 32000, None, None, None, None).unwrap_or_default();
        _ = ShowWindow(wall, SW_SHOWNOACTIVATE);
        check!(RegisterDragDrop(wall, &catcher).is_ok());
        let note = Note { title: "Copied".to_string(), image: snipt::output::load_image_file(&file, None), copy: file.clone(), ..Default::default() };
        for grabbed in [true, false] {
            // by the picture, then by a button, which is not a handle
            show_toast(note.clone());
            let toast = toast().map(|t| t.hwnd).unwrap_or_default();
            check!(text_of(toast) == "Copied"); // for screen readers
            check!(!toast.is_invalid());
            if toast.is_invalid() {
                break;
            }
            let mut r = RECT::default();
            _ = GetClientRect(toast, &mut r);
            let (x, y) = (if grabbed { r.right / 8 } else { r.right - r.bottom / 2 }, r.bottom / 2);
            let spot = |x: i32, y: i32| LPARAM(((y as u16 as u32) << 16 | x as u16 as u32) as isize);
            let mut keys = [0u8; 256];
            keys[1] = 0x80;
            _ = SetKeyboardState(&keys);
            SendMessageW(toast, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(spot(x, y)));
            let me = GetCurrentThreadId();
            let desk_number = desk.0 as isize;
            // lets go a moment later, by telling the window that listens to the mouse during a drag
            let release = std::thread::spawn(move || {
                _ = SetThreadDesktop(HDESK(desk_number as *mut _));
                for i in 0..10 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    let (what, held) = if i < 3 { (WM_MOUSEMOVE, 1usize) } else { (WM_LBUTTONUP, 0) };
                    let mut window = HWND::default();
                    while let Ok(next) = FindWindowExW(Some(HWND_MESSAGE), Some(window), w!("CLIPBRDWNDCLASS"), PCWSTR::null()) {
                        window = next;
                        if GetWindowThreadProcessId(window, None) == me {
                            _ = PostMessageW(Some(window), what, WPARAM(held), LPARAM(5 << 16 | 5));
                        }
                    }
                    unsafe extern "system" fn each(window: HWND, what: LPARAM) -> windows::core::BOOL {
                        if class_of(window) == "CLIPBRDWNDCLASS" {
                            unsafe { _ = PostMessageW(Some(window), what.0 as u32, WPARAM((what.0 as u32 == WM_MOUSEMOVE) as usize), LPARAM(5 << 16 | 5)) };
                        }
                        true.into()
                    }
                    _ = EnumThreadWindows(me, Some(each), LPARAM(what as isize));
                }
            });
            let before = caught.lock().unwrap().dropped;
            SendMessageW(toast, WM_MOUSEMOVE, Some(WPARAM(1)), Some(spot(x - 30, y)));
            let gone = !toast_is_open();
            _ = release.join();
            keys[1] = 0;
            _ = SetKeyboardState(&keys);
            let now = caught.lock().unwrap();
            check!(now.dropped - before == grabbed as i32);
            if grabbed {
                check!(gone && now.entered == 1 && now.got == file); // taken, so the note has done its job
            }
        }
        settle(20);
        close_toast();
        _ = RevokeDragDrop(wall);
        _ = DestroyWindow(wall);
        OleUninitialize();
    }
}

// ---------------------------------------------------------------- GIFs

#[derive(Default)]
struct Played {
    pictures: Vec<Image>,
    delays: Vec<i32>,
}

/// The way any viewer puts it together
fn play(path: &str) -> Played {
    use windows::Win32::Graphics::Imaging::*;
    let mut out = Played::default();
    _ = (|| -> windows::core::Result<()> {
        unsafe {
            let decoder = wic().CreateDecoderFromFilename(PCWSTR(wide(path).as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            let mut canvas: Option<Image> = None;
            for i in 0..decoder.GetFrameCount()? {
                let frame = decoder.GetFrame(i)?;
                let (mut w, mut h) = (0, 0);
                frame.GetSize(&mut w, &mut h)?;
                let about = frame.GetMetadataQueryReader()?;
                let number = |name: PCWSTR| {
                    let mut v = StructuredStorage::PROPVARIANT::default();
                    _ = about.GetMetadataByName(name, &mut v);
                    let inner = &v.Anonymous.Anonymous;
                    if inner.vt.0 == 18 { inner.Anonymous.uiVal as i32 } else { -1 } // a 16-bit number, the only kind these are
                };
                let (left, top) = (number(w!("/imgdesc/Left")), number(w!("/imgdesc/Top")));
                let pixels = wic().CreateFormatConverter()?;
                pixels.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
                let mut part = Image::new(w as i32, h as i32);
                pixels.CopyPixels(std::ptr::null(), w * 4, std::slice::from_raw_parts_mut(part.px.as_mut_ptr() as *mut u8, (w * h * 4) as usize))?;
                let mut next = canvas.take().unwrap_or_else(|| Image::new(w as i32, h as i32));
                for y in 0..h as i32 {
                    for x in 0..w as i32 {
                        if part.at(x, y) >> 24 != 0 {
                            next.set(left + x, top + y, part.at(x, y));
                        }
                    }
                }
                out.pictures.push(next.clone());
                canvas = Some(next);
                out.delays.push(number(w!("/grctlext/Delay")));
            }
        }
        Ok(())
    })();
    out
}

/// The average difference, and the worst.
fn difference(a: &Image, b: &Image) -> (f64, i32) {
    let (mut sum, mut worst) = (0f64, 0);
    for (p, q) in a.px.iter().zip(b.px.iter()) {
        for shift in [0, 8, 16] {
            let d = ((p >> shift & 255) as i32 - (q >> shift & 255) as i32).abs();
            sum += d as f64;
            worst = worst.max(d);
        }
    }
    (sum / (a.w * a.h * 3) as f64, worst)
}

/// A short video of the same pictures, made without a graphics card
fn write_video(path: &str, pictures: &[Image], per_picture: usize) -> bool {
    use snipt::late;
    use windows::Win32::Media::MediaFoundation::*;
    let (w, h) = (pictures[0].w as u32, pictures[0].h as u32);
    if !snipt::gif::has_media() || late::mf_startup(false).is_err() {
        return false;
    }
    let made = (|| -> windows::core::Result<()> {
        unsafe {
            let (file, raw) = (late::mf_media_type()?, late::mf_media_type()?);
            for kind in [&file, &raw] {
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                late::pair(kind, &MF_MT_FRAME_SIZE, w, h);
                late::pair(kind, &MF_MT_FRAME_RATE, 60, 1);
                late::pair(kind, &MF_MT_PIXEL_ASPECT_RATIO, 1, 1);
            }
            file.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            file.SetUINT32(&MF_MT_AVG_BITRATE, 20000000)?;
            raw.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            raw.SetUINT32(&MF_MT_DEFAULT_STRIDE, w * 4)?;
            let writer = late::mf_sink_writer(path, &late::mf_attributes(1)?)?;
            let stream = writer.AddStream(&file)?;
            writer.SetInputMediaType(stream, &raw, None)?;
            writer.BeginWriting()?;
            for i in 0..pictures.len() * per_picture {
                let buffer = late::mf_memory_buffer(w * h * 4)?;
                let mut data = std::ptr::null_mut();
                buffer.Lock(&mut data, None, None)?;
                std::ptr::copy_nonoverlapping(pictures[i / per_picture].px.as_ptr() as *const u8, data, (w * h * 4) as usize);
                buffer.Unlock()?;
                buffer.SetCurrentLength(w * h * 4)?;
                let sample = late::mf_sample()?;
                sample.AddBuffer(&buffer)?;
                sample.SetSampleTime(i as i64 * 10000000 / 60)?;
                sample.SetSampleDuration(10000000 / 60)?;
                writer.WriteSample(stream, &sample)?;
            }
            writer.Finalize()
        }
    })();
    late::mf_shutdown();
    made.is_ok()
}

fn test_gif() {
    use snipt::gif::*;
    use std::sync::atomic::AtomicBool;
    _ = std::fs::create_dir_all(test_folder());
    let path = format!("{}\\Snipt moving.gif", test_folder());
    let screen = desktop(1600, 900, 1.0);
    // a window that scrolls, with a pause in the middle
    let frames: Vec<Image> = (0..8).map(|i: i32| crop(&screen, bx(140 + i.min(4) * 30 + if i > 5 { i * 11 } else { 0 }, 90, 480, 300)).unwrap()).collect();
    let mut writer = GifWriter::default();
    check!(writer.open(&path, 480, 300));
    for f in &frames {
        check!(writer.add(&f.px, 5));
    }
    check!(writer.close());
    let played = play(&path);
    check!(played.pictures.len() == 7); // the two that are the same became one that stays longer
    if played.pictures.len() == 7 {
        check!(played.delays[3] == 5 && played.delays[4] == 10 && played.delays[5] == 5);
        let mut shown = 0;
        for i in 0..8 {
            let (average, worst) = difference(&frames[i], &played.pictures[shown]);
            check!(average < 1.5 && worst < 60);
            if i != 4 {
                shown += 1;
            }
        }
    }
    _ = std::fs::remove_file(&path);
    {
        // A photograph has more colours than a GIF holds, and noise is the worst there is
        let mut photo = Image::new(300, 200);
        for y in 0..200u32 {
            for x in 0..300u32 {
                photo.set(x as i32, y as i32, 0xFF000000 | (x * 255 / 300) << 16 | (y * 255 / 200) << 8 | ((x + y) * 255 / 500));
            }
        }
        let mut w = GifWriter::default();
        check!(w.open(&path, 300, 200));
        w.add(&photo.px, 5);
        let mut seed = 5u32;
        let mut noise = Image::new(300, 200);
        for p in noise.px.iter_mut() {
            *p = 0xFF000000 | next(&mut seed) >> 8;
        }
        w.add(&noise.px, 5);
        w.add(&photo.px, 5);
        check!(w.close());
        let p = play(&path);
        check!(p.pictures.len() == 3);
        if p.pictures.len() == 3 {
            let first = difference(&photo, &p.pictures[0]);
            check!(first.0 < 8.0 && first.1 < 48);
            check!(difference(&photo, &p.pictures[2]).0 < 10.0);
        }
        _ = std::fs::remove_file(&path);
    }
    for w in [1, 2, 3] {
        // tiny ones, and one colour
        let dot = Image::filled(w, 1, 0xFFFF4A1C);
        let mut g = GifWriter::default();
        check!(g.open(&path, w, 1) && g.add(&dot.px, 5) && g.close());
        let p = play(&path);
        check!(p.pictures.len() == 1 && p.pictures[0].px[w as usize - 1] == 0xFFFF4A1C);
        _ = std::fs::remove_file(&path);
    }
    // From a video. Its pictures lie in memory in whole blocks of 16, which an odd size does not fill.
    let (percent, stop) = (AtomicI32::new(0), AtomicBool::new(false));
    let none = Size { w: 0, h: 0 };
    for (w, h) in [(326, 218), (480, 272), (250, 402)] {
        let video = format!("{}\\Snipt video.mp4", test_folder());
        let pictures: Vec<Image> = (0..4).map(|i| crop(&screen, bx(150 + 40 * i, 130, w, h)).unwrap()).collect();
        if !write_video(&video, &pictures, 12) {
            println!("  video to GIF skipped: no video encoder here");
            _ = std::fs::remove_file(&video);
            break;
        }
        check!(make_gif(&video, &path, none, &percent, &stop, None) == GifResult::Done && percent.load(Relaxed) == 100);
        let p = play(&path);
        check!(p.pictures.len() >= 4);
        let mut time = 0;
        for (i, picture) in p.pictures.iter().enumerate() {
            let same_size = picture.w == w && picture.h == h;
            let off = if same_size { difference(&pictures[(time / 20).min(3) as usize], picture).0 } else { 255.0 }; // each stays for a fifth of a second
            if off > 4.0 {
                println!("  {w}x{h} picture {i} is {off:.1} off");
            }
            check!(same_size && off < 4.0);
            time += p.delays[i];
        }
        check!(time == 80);
        _ = std::fs::remove_file(&path);
        stop.store(true, Relaxed);
        check!(make_gif(&video, &path, none, &percent, &stop, None) == GifResult::Stopped && !exists(&path)); // nothing half done is left
        PRETEND_NO_MEDIA.store(true, Relaxed); // a Windows without video says so, instead of crashing
        stop.store(false, Relaxed);
        check!(make_gif(&video, &path, none, &percent, &stop, None) == GifResult::Unreadable);
        PRETEND_NO_MEDIA.store(false, Relaxed);
        _ = std::fs::remove_file(&video);
    }
    let size = |w, h| Size { w, h };
    let (a, b, c) = (gif_size(size(1920, 1080), size(640, 360)), gif_size(size(2560, 1440), size(2560, 1440)), gif_size(size(1080, 1080), none));
    check!(a.w == 640 && a.h == 360 && b.w == 960 && b.h == 540 && c.w == 960);
    let broken = format!("{}\\Snipt broken.mp4", test_folder());
    _ = std::fs::write(&broken, [1, 2, 3]);
    check!(make_gif(&broken, &path, none, &percent, &stop, None) == GifResult::Unreadable && !exists(&path));
    _ = std::fs::remove_file(&broken);
}

// ---------------------------------------------------------------- the note

fn test_notes() {
    use snipt::popups::*;
    let picture = crop(&desktop(1600, 900, 1.0), bx(140, 90, 860, 520)).map(ImageRef::new);
    let looks = [("note-1-drag", false, 0, 0), ("note-2-edit", false, DO_EDIT, 0), ("note-3-video", false, DO_GIF, 1), ("note-4-code", false, 0, 2), ("note-5-making", false, 0, 3), ("note-6-video-arabic", true, DO_GIF, 1), ("note-7-making-arabic", true, 0, 3)];
    for (name, arabic, hot, kind) in looks {
        settings().arabic = arabic;
        let mut t = Toast::default();
        t.scale = 1.0;
        t.note.title = l([S::Copied, S::SavedAndCopied, S::CodeCopied, S::MakingGif][kind]).to_string();
        t.note.text = ["860 \u{00D7} 520", "Snipt 2026-12-22 at 09.05.30.mp4", "https://example.com/menu", "42%"][kind].to_string();
        match kind {
            0 => (t.note.image, t.note.copy) = (picture.clone(), "x".to_string()),
            1 => (t.note.file, t.note.gif) = ("x".to_string(), (640, 360)),
            2 => t.note.link = t.note.text.clone(),
            _ => (t.note.kind, t.note.hint) = (ToastKind::Wait, l(S::MakingGifNote).to_string()),
        }
        t.hot = hot;
        t.over = kind < 2;
        t.render();
        shot(&t.back, name);
        check!(t.zones.len() == [3, 3, 1, 0][kind]);
        for z in &t.zones {
            check!(z.0.left >= 0 && z.0.right <= t.back.w);
        }
    }
    settings().arabic = false;
}

/// Only ever inside this run's own
fn empty_folder(folder: &str) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if file.file_type().is_ok_and(|kind| !kind.is_dir()) {
            _ = std::fs::remove_file(file.path());
        }
    }
    _ = std::fs::remove_dir(folder);
}

pub fn test_sharing() {
    let before = settings().clone();
    NEVER_SAVE.store(true, Relaxed);
    test_codes();
    test_private();
    test_hiding();
    test_backdrop();
    test_editing();
    test_history();
    test_dragging();
    check!(finishes_in(20000, whole_drag));
    test_gif();
    test_notes();
    empty_folder(&format!("{}\\mine", test_folder()));
    empty_folder(&format!("{}\\dropped here", test_folder()));
    *settings() = before;
    NEVER_SAVE.store(false, Relaxed);
}

// ---------------------------------------------------------------- by hand

/// A text file with one picture on every line
pub fn read_codes_in(list: &str) -> i32 {
    let Ok(lines) = std::fs::read_to_string(list) else { return 1 };
    for path in lines.lines().map(str::trim).filter(|path| !path.is_empty()) {
        let image = snipt::output::load_image_file(path, None);
        let start = ticks();
        let all = image.map(|image| read_codes(&image).join("\x1F")).unwrap_or_default();
        println!("{path}\t{}\t{all}", ticks() - start);
    }
    0
}

/// gif in.mp4 out.gif width height
pub fn gif_test(a: &[String]) -> i32 {
    use std::sync::atomic::{AtomicBool, AtomicI64};
    let (percent, stop, bytes) = (AtomicI32::new(0), AtomicBool::new(false), AtomicI64::new(0));
    let start = ticks();
    let most = Size { w: a[2].parse().unwrap_or(0), h: a[3].parse().unwrap_or(0) };
    let result = snipt::gif::make_gif(&a[0], &a[1], most, &percent, &stop, Some(&bytes));
    println!("result {}, {} bytes, {} ms", result as i32, bytes.load(Relaxed), ticks() - start);
    result as i32
}

pub fn mounts(folder: &str) -> i32 {
    let picture = crop(&desktop(1600, 900, 1.0), bx(140, 90, 860, 520)).unwrap();
    for style in 1..=BACKDROPS {
        if let Some(mounted) = mount(&picture, &Backdrop { style, room: 1, shadow: true, round: true }, 1.0, None) {
            _ = std::fs::write(format!("{folder}\\mount-{style}.png"), snipt::output::encode(&mounted, false));
        }
    }
    0
}

/// How Windows reads the same line in other shapes.
fn trials(page: &Image, line: Rect, step: i32) {
    let strip = crop(page, line.grow(4).clip(&bx(0, 0, page.w, page.h))).unwrap();
    let remade = |of: &Image, w: i32, h: i32, from: &dyn Fn(f32, f32) -> (f32, f32)| {
        let mut out = Image::filled(w, h, 0xFFFFFFFF);
        for y in 0..h {
            for x in 0..w {
                let (a, b) = from(x as f32 + 0.5, y as f32 + 0.5);
                let (a, b) = (a - 0.5, b - 0.5);
                let (x0, y0) = (a.floor(), b.floor());
                let at = |x: f32, y: f32| if x < 0.0 || y < 0.0 || x >= of.w as f32 || y >= of.h as f32 { 255.0 } else { (of.at(x as i32, y as i32) & 255) as f32 };
                let (fx, fy) = (a - x0, b - y0);
                let v = (at(x0, y0) * (1.0 - fx) + at(x0 + 1.0, y0) * fx) * (1.0 - fy) + (at(x0, y0 + 1.0) * (1.0 - fx) + at(x0 + 1.0, y0 + 1.0) * fx) * fy;
                out.row_mut(y)[x as usize] = 0xFF000000 | (v as u32) * 0x010101;
            }
        }
        out
    };
    for (what, of) in [("strip", &strip), ("page", page)] {
        let (w, h) = (of.w, of.h);
        let said = |name: &str, i: Image| println!("  trial {what} {name}: {:?}", snipt::ocr::read_text(&i).map(|t| t.unwrap_or_default().replace("Revenue grew in every region, up from spring.", "~").replace("\r\n", " / ")));
        said("as it is", remade(of, w, h, &|x, y| (x, y)));
        for lean in [0.1f32, 0.2, 0.35] {
            said(&format!("lean {lean}"), remade(of, w, h, &|x, y| (x + (y % step as f32 - step as f32 / 2.0) * lean, y)));
        }
        for wide in [0.8f32, 1.3, 1.6, 2.0] {
            said(&format!("wide {wide}"), remade(of, (w as f32 * wide) as i32, h, &|x, y| (x / wide, y)));
        }
        for zoom in [0.7f32, 1.5, 2.5] {
            said(&format!("zoom {zoom}"), remade(of, (w as f32 * zoom) as i32, (h as f32 * zoom) as i32, &|x, y| (x / zoom, y / zoom)));
        }
        said("turned", remade(of, w, h, &|x, y| (x + (y - h as f32 / 2.0) * 0.03, y - (x - w as f32 / 2.0) * 0.03)));
        let mut thick = remade(of, w, h, &|x, y| (x, y));
        for y in 0..h {
            let was = thick.row(y).to_vec();
            for x in 1..w as usize {
                thick.row_mut(y)[x] = was[x].min(was[x - 1]);
            }
        }
        said("thick", thick);
        let mut dark = remade(of, w, h, &|x, y| (x, y));
        for y in 0..h {
            dark.row_mut(y).iter_mut().for_each(|p| *p = 0xFF000000 | !*p & 0xFFFFFF);
        }
        said("dark", dark);
    }
}

/// What the search for private things finds in a picture, however long it takes.
fn found_in(image: ImageRef) -> PrivateAreas {
    let answers = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("answers"), WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap_or_default() };
    snipt::ocr::find_private_async(answers, image, 1);
    let got: Option<Box<PrivateAreas>> = wait_for(snipt::WM_PRIVATE, 120000).map(|(_, l)| unsafe { take(LPARAM(l)) });
    unsafe { _ = DestroyWindow(answers) };
    got.map(|g| *g).unwrap_or_default()
}

pub fn private_in(path: &str) -> i32 {
    let Some(image) = snipt::output::load_image_file(path, None) else { return 1 };
    for r in found_in(image).areas {
        println!("{} {} {} {}", r.left, r.top, r.right, r.bottom);
    }
    0
}

// ---------------------------------------------------------------- the pictures in the read-me, drawn by Snipt itself

fn frozen(o: &mut Overlay, part: Rect) -> Image {
    o.render(&bx(0, 0, o.back.w, o.back.h));
    crop(&o.back.to_image(), part).unwrap()
}

fn put(s: &Surface, image: &Image, x: i32, y: i32) {
    s.draw_image(image, &bx(x, y, image.w, image.h));
}

pub fn pictures(folder: &str) -> i32 {
    use snipt::history::*;
    use snipt::popups::*;
    use snipt::recordbar::{RecordBar, Stage as BarStage};
    use snipt::widget::{self, Widget};
    NEVER_SAVE.store(true, Relaxed);
    (settings().arabic, settings().dark) = (false, false);
    settings().folder = format!("{}\\mine", test_folder());
    settings().backdrop = 3;
    let (tile, window) = (bx(0, 0, 1120, 700), bx(140, 90, 860, 520));
    let save = |image: &Image, name: &str| _ = std::fs::write(format!("{folder}\\{name}.png"), snipt::output::encode(image, false));
    let paper = |w: i32, h: i32, grid: f32| {
        let mut s = Surface::default();
        s.create(w, h);
        s.begin(None);
        s.paper(&bx(0, 0, w, h), grid);
        s
    };
    let screen = one_screen(1920, 1080, 1.0);

    {
        // Point and click
        let mut rig = Rig::new(Mode::Area);
        rig.overlay.learn(vec![snipt::parts::Part { window: FOLDER.0 as isize, r: bx(172, 330, 470, 256), panel: true, scrolls: false, frame: false }], point(0, 0));
        rig.overlay.drag(point(560, 430), false);
        save(&frozen(&mut rig.overlay, tile), "point");
    }
    settings().copy_right_away = false;
    let marked = {
        // Marking up
        let mut rig = Rig::new(Mode::Area);
        rig.drag_from(point(window.left, window.top), point(window.right, window.bottom));
        rig.overlay.key_down('H' as u32, false, false);
        rig.drag_with(point(176, 215), point(520, 215), true);
        rig.overlay.key_down('R' as u32, false, false);
        rig.drag_from(point(530, 378), point(616, 598));
        rig.overlay.key_down('A' as u32, false, false);
        rig.drag_from(point(760, 330), point(634, 400));
        rig.overlay.key_down('N' as u32, false, false);
        rig.drag_from(point(576, 168), point(576, 168));
        rig.overlay.key_down('T' as u32, false, false);
        rig.overlay.key_down('2' as u32, false, false);
        rig.overlay.down(point(770, 290));
        rig.overlay.up(point(770, 290), false);
        for c in "Best month yet".encode_utf16() {
            rig.overlay.type_char(c);
        }
        rig.overlay.key_down(0x1B, false, false);
        let marked = frozen(&mut rig.overlay, tile);
        save(&marked, "markup");
        marked
    };
    {
        // On a background
        let mut rig = Rig::new(Mode::Area);
        rig.drag_from(point(160, 130), point(760, 450));
        rig.overlay.key_down('F' as u32, false, false);
        save(&frozen(&mut rig.overlay, tile), "background");
    }
    {
        // Covered by the real search, not by hand
        let mut rig = Rig::new(Mode::Area);
        let asked: Rc<RefCell<Option<(ImageRef, i32)>>> = Rc::default();
        let theirs = asked.clone();
        rig.overlay.on_hide = Some(Box::new(move |image, ticket| *theirs.borrow_mut() = Some((image, ticket))));
        rig.drag_from(point(window.left, window.top), point(window.right, window.bottom));
        rig.overlay.key_down('X' as u32, false, false);
        if let Some((image, ticket)) = asked.borrow_mut().take() {
            let mut found = found_in(image);
            found.ticket = ticket;
            rig.overlay.hide(&found);
        }
        save(&frozen(&mut rig.overlay, tile), "hide");
    }
    {
        // After a snip: the notes, and the week
        let desktop = desktop(1600, 900, 1.0);
        let cuts = [window, bx(1060, 260, 380, 380), bx(160, 320, 500, 280), bx(160, 130, 600, 200), bx(500, 160, 900, 520), bx(172, 135, 420, 70)];
        let (mut snips, mut small) = (Vec::new(), Vec::new());
        let now = snipt::output::local_time();
        for i in 0..12i32 {
            let mut taken = now;
            taken.wHour = (16 - i) as u16;
            taken.wMinute = ((i * 17 + 5) % 60) as u16;
            let film = i == 3;
            snips.push(snipt::output::Snip { path: String::new(), name: if film { "a.mp4" } else { "a.png" }.to_string(), taken, saved: film });
            let mut p = crop(&desktop, cuts[(i as usize * 5) % 6]).unwrap();
            if i % 4 == 1 {
                p = mount(&p, &Backdrop { style: 1 + i % 6, room: 1, shadow: true, round: true }, 1.0, None).unwrap();
            }
            let k = 120.0 / 78.0;
            let (w, h) = (p.w.min((p.h as f64 * k) as i32), p.h.min((p.w as f64 / k) as i32));
            small.push((!film).then(|| {
                let mut thumb = shrink_to(&crop(&p, bx((p.w - w) / 2, (p.h - h) / 2, w, h)).unwrap(), 156, 102);
                thumb.px.iter_mut().for_each(|p| *p |= 0xFF000000);
                ImageRef::new(thumb)
            }));
        }
        let mut h = History::new(Screen { work: bx(0, 0, 1920, 1032), ..screen });
        h.scale = 1.3;
        h.load(snips);
        h.thumbs = small;
        h.hot = id_of(4, snipt::history::DO_EDIT);
        h.render();
        let mut s = paper(tile.w(), tile.h(), 1.5);
        put(&s, &h.back.to_image(), 596, (tile.h() - h.back.h) / 2);
        let mut y = 176;
        for kind in 0..3 {
            let mut t = Toast::default();
            t.scale = 1.3;
            t.note.title = l([S::Copied, S::SavedAndCopied, S::CodeCopied][kind]).to_string();
            t.note.text = ["860 \u{00D7} 520", "Screen recording.mp4", "https://example.com/menu"][kind].to_string();
            match kind {
                0 => (t.note.image, t.note.copy, t.over) = (crop(&desktop, window).map(ImageRef::new), "x".to_string(), true),
                1 => (t.note.file, t.note.gif, t.over, t.hot) = ("x".to_string(), (640, 360), true, snipt::popups::DO_GIF),
                _ => t.note.link = t.note.text.clone(),
            }
            t.render();
            put(&s, &t.back.to_image(), 48, y);
            y += t.back.h + 34;
        }
        s.end();
        save(&s.to_image(), "recent");
    }
    {
        // Recording
        let mut bar = RecordBar::default();
        bar.area = window;
        bar.lines = 1080;
        bar.stage = BarStage::Ready;
        bar.render();
        let mut s = Surface::default();
        s.create(1600, 900);
        s.begin(None);
        put(&s, &desktop(1600, 900, 1.0), 0, 0);
        s.frame(&window.grow(2), accent(), 2);
        put(&s, &bar.back.to_image(), (window.left + window.right - bar.back.w) / 2, window.bottom + 12);
        s.end();
        save(&crop(&s.to_image(), tile).unwrap(), "record");
    }
    for night in [false, true] {
        // the menu: English by day, Arabic by night
        settings().copy_right_away = true;
        (settings().arabic, settings().dark) = (night, night);
        settings().folder = "C:\\Users\\Someone\\Pictures\\Snipt".to_string();
        let mut menu = Widget::new(screen);
        menu.open = true;
        menu.render();
        save(&menu.back.to_image(), if night { "widget-arabic" } else { "widget" });
        (settings().arabic, settings().dark) = (false, false);
    }
    {
        // The logo alone, in the size GitHub shows when someone shares the link
        let mut s = paper(1280, 640, 2.5);
        let high = 188.0f32;
        let wide = 152.0 * high / 32.0;
        s.wordmark(((1280.0 - wide) / 2.0).round(), ((640.0 - high) / 2.0).round(), high, INK);
        s.end();
        save(&s.to_image(), "logo");
    }
    {
        // The banner
        settings().copy_right_away = true;
        let mut menu = Widget::new(screen);
        menu.scale = 1.25;
        menu.hot = widget::TILE_FIRST;
        menu.render();
        let mut s = paper(1600, 760, 2.0);
        s.wordmark(96.0, 96.0, 84.0, INK);
        s.say("Screenshots and screen video for Windows,", &bx(96, 218, 620, 46), 27.0, INK, Align::Left);
        s.say("in one small file.", &bx(96, 256, 620, 46), 27.0, INK, Align::Left);
        let shot = crop(&marked, bx(100, 40, 940, 621)).unwrap();
        s.fill(&bx(740, 65, shot.w, shot.h).grow(1), INK);
        put(&s, &shot, 740, 65);
        put(&s, &menu.back.to_image(), 96, 760 - 48 - menu.back.h);
        s.end();
        save(&s.to_image(), "banner");
    }
    0
}
