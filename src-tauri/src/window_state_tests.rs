use super::*;

const MAIN: Area = Area {
    x: 0,
    y: 0,
    w: 1920,
    h: 1080,
};
const RIGHT: Area = Area {
    x: 1920,
    y: 0,
    w: 1280,
    h: 1024,
};

fn at(x: i32, y: i32, w: u32, h: u32) -> Saved {
    Saved {
        x,
        y,
        w,
        h,
        maximized: false,
    }
}

#[test]
fn a_window_fully_on_a_screen_stays_where_it_was() {
    let s = at(100, 80, 1320, 840);
    assert_eq!(fit(s, &[MAIN]), Fit::At(s));
    assert_eq!(fit(s, &[MAIN, RIGHT]), Fit::At(s));
}

#[test]
fn a_window_on_a_second_screen_stays_there_while_that_screen_is_connected() {
    let s = at(2000, 40, 1000, 700);
    assert_eq!(fit(s, &[MAIN, RIGHT]), Fit::At(s));
}

#[test]
fn a_window_whose_screen_was_unplugged_is_centred_on_the_main_screen() {
    let s = Saved {
        maximized: true,
        ..at(2000, 40, 1000, 700)
    };
    assert_eq!(
        fit(s, &[MAIN]),
        Fit::Centred {
            w: 1000,
            h: 700,
            maximized: true
        }
    );
    // Also the usual "off to the side after a resolution change".
    assert_eq!(
        fit(at(-5000, -5000, 800, 600), &[MAIN]),
        Fit::Centred {
            w: 800,
            h: 600,
            maximized: false
        }
    );
}

#[test]
fn a_window_larger_than_the_screen_is_made_to_fit_it() {
    let s = at(0, 0, 4000, 3000);
    let Fit::At(f) = fit(s, &[MAIN]) else {
        panic!("should open at the screen")
    };
    assert_eq!((f.w, f.h), (1920, 1080));
    assert_eq!(
        fit(at(9000, 9000, 4000, 3000), &[MAIN]),
        Fit::Centred {
            w: 1920,
            h: 1080,
            maximized: false
        }
    );
}

#[test]
fn a_window_mostly_off_screen_is_pulled_back_so_its_title_strip_can_be_grabbed() {
    // Dragged far to the right and down: only a sliver is left on the screen.
    let Fit::At(f) = fit(at(1900, 1070, 1320, 840), &[MAIN]) else {
        panic!("overlaps the screen")
    };
    assert!(f.x <= 1920 - REACHABLE as i32);
    assert!(f.y <= 1080 - REACHABLE as i32);
    // Dragged above the top edge: the strip would be unreachable.
    let Fit::At(f) = fit(at(100, -300, 1320, 840), &[MAIN]) else {
        panic!("overlaps the screen")
    };
    assert_eq!(f.y, 0);
    // Dragged far to the left: some of it stays visible.
    let Fit::At(f) = fit(at(-1300, 50, 1320, 840), &[MAIN]) else {
        panic!("overlaps the screen")
    };
    assert!(f.x + 1320 >= REACHABLE as i32);
}

#[test]
fn with_no_screen_information_the_saved_place_is_kept() {
    let s = at(5, 5, 900, 600);
    assert_eq!(fit(s, &[]), Fit::At(s));
}

#[test]
fn a_damaged_or_empty_file_is_ignored() {
    assert_eq!(parse("not json"), None);
    assert_eq!(parse(r#"{"x":1,"y":2,"w":0,"h":10}"#), None);
    assert_eq!(
        parse(r#"{"x":1,"y":2,"w":300,"h":200}"#),
        Some(at(1, 2, 300, 200))
    );
    assert_eq!(
        parse(r#"{"x":-3,"y":2,"w":300,"h":200,"maximized":true}"#),
        Some(Saved {
            maximized: true,
            ..at(-3, 2, 300, 200)
        })
    );
}
