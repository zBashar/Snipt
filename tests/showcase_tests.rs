//! Pictures for the films: the real drawing code of Snipt over a wallpaper, large. Nothing is checked here.
//! `snipt-tests.exe showcase <folder> <stage>` writes them as jpg files; `stage` holds the wallpapers and sample snips.
use crate::*;
use snipt::history::History;
use snipt::output::*;

const W: i32 = 1920;
const H: i32 = 1080;

fn keep(back: &Surface, folder: &str, name: &str) {
    _ = std::fs::write(format!("{folder}\\{name}.jpg"), encode(&back.to_image(), true));
}

fn screen(scale: f32) -> Screen {
    Screen { bounds: bx(0, 0, W, H), work: bx(0, 0, W, H), scale, primary: true }
}

fn wall(stage: &str, name: &str) -> Option<Image> {
    load_image_file(&format!("{stage}\\{name}.jpg"), None).map(|i| (*i).clone())
}

/// The menu in the middle of the screen, or with its middle at `x`.
fn menu(scale: f32, x: i32, open: bool, styles: bool) -> snipt::widget::Widget {
    let screen = screen(scale);
    let mut menu = snipt::widget::Widget::new(screen);
    (menu.scale, menu.open, menu.styles, menu.hot) = (scale, open, styles, snipt::widget::NONE);
    menu.render();
    let size = Size { w: menu.back.w, h: menu.back.h };
    menu.home = snipt::widget::home_of(&bx(x - size.w / 2, (H - size.h) / 2, size.w, size.h), &screen);
    menu.take_glass();
    menu.render();
    menu
}

pub fn showcase(folder: &str, stage: &str) -> i32 {
    _ = std::fs::create_dir_all(folder);
    test_settings();
    settings().folder = "C:\\Users\\You\\Pictures\\Snipt".to_string();
    settings().copy_right_away = true;
    settings().glass = true;
    let on_stage = |image: Option<Image>| *snipt::glass::STAGE.lock().unwrap() = image;
    on_stage(wall(stage, "violet"));
    for style in &snipt::kit::STYLES {
        for dark in [true, false] {
            (snipt::style::own().look, snipt::style::own().colour, settings().dark, settings().arabic) = (style.name.to_string(), None, dark, false);
            let name = format!("{}-{}", style.name.to_lowercase().replace(' ', "-"), if dark { "dark" } else { "light" });
            println!("ROUND {name} {}", snipt::glass::round(1.0));
            keep(&menu(2.5, W / 2, false, false).back, folder, &format!("menu-{name}"));
            if dark {
                keep(&menu(1.1, W / 2, true, true).back, folder, &format!("choose-{name}"));
            }
        }
    }
    snipt::style::own().look = "Liquid Glass".to_string();
    on_stage(wall(stage, "amber"));
    for (arabic, dark) in [(false, true), (true, true), (true, false), (false, false)] {
        (settings().arabic, settings().dark) = (arabic, dark);
        keep(&menu(2.5, W / 2, false, false).back, folder, &format!("menu-{}-{}", if arabic { "arabic" } else { "english" }, if dark { "dark" } else { "light" }));
    }
    (settings().arabic, settings().dark) = (false, true);
    for i in (1..=9).rev() {
        if let Some(snip) = load_image_file(&format!("{stage}\\snips\\{i}.jpg"), None) {
            remember(&snip, Some(&sharing_tests::at_time(50 - i as u16 * 4, 9)));
        }
    }
    let list = recent_snips();
    println!("{} snips", list.len());
    let mut h = History::new(screen(1.9));
    h.scale = 1.9;
    h.load(list.into_iter().take(9).collect());
    for i in 0..h.snips.len() {
        h.thumbs[i] = load_image_file(&h.snips[i].path, Some((500, 325))).and_then(|t| {
            let k = 120.0 / 78.0;
            let w = t.w.min((t.h as f64 * k) as i32);
            let mut cut = crop(&t, bx((t.w - w) / 2, 0, w, t.h.min((w as f64 / k) as i32)))?;
            cut.px.iter_mut().for_each(|p| *p |= 0xFF000000);
            Some(ImageRef::new(cut))
        });
    }
    h.render();
    let size = Size { w: h.back.w, h: h.back.h };
    // it looks at the corner of the screen while it has no window, so the wallpaper is moved under it
    on_stage(wall(stage, "teal").and_then(|t| crop(&t, bx((W - size.w) / 2, (H - size.h) / 2, size.w, size.h.min(H)))));
    h.glass = None;
    h.render();
    keep(&h.back, folder, "recent");
    0
}
