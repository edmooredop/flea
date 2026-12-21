//! Chooser Created column visibility, header menu toggle, sorting and narrow-window drop.
use super::{answer, fixture, title, Column, Fixture, Line};
use crate::g2::context_menus::menu::Face;
use crate::g2::picker_portal::ipc::PickerGeometry;
use crate::window::settings::store::{Update, Worker};
use flea::jsondoc::Json;
use gpui::{point, px, Modifiers, MouseButton, Pixels, Point, TestAppContext};

fn answer_with_birth(f: &mut Fixture, listing: u64) {
    f.listing.say(Line::Reply(format!(
        r#"{{"t":"listed","n":2,"v":{listing},"w":true,"path":"/d/sub"}}"#
    )));
    f.listing.say(Line::Reply(format!(
        r#"{{"t":"rows","start":0,"listing":{listing},"rows":[{{"n":"a.txt","d":false,"s":3,"m":1700000000,"b":1760600000,"p":33188,"i":"text-x-generic"}},{{"n":"b.txt","d":false,"s":9,"m":1700000005,"b":1760600500,"p":33188,"i":"text-x-generic"}}]}}"#
    )));
    f.cx.run_until_parked();
}

fn open_created_menu(f: &mut Fixture, label: &str) -> Point<Pixels> {
    let at = title(f, None);
    f.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    f.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    f.cx.run_until_parked();
    f.read(|picker| {
        let menu = picker.popup_menu.menu.borrow();
        assert!(menu.opened());
        assert_eq!(menu.face, Face::Header);
        let card = menu.card.as_ref().unwrap();
        assert_eq!(card.entries.len(), 2);
        assert_eq!(
            card.entries[1]
                .label
                .as_ref()
                .unwrap()
                .resolve(&picker.locale.catalog),
            label
        );
        point(
            px(card.frame.x + card.frame.w / 2.),
            px(card.row_screen_top(1) + 8.),
        )
    })
}

fn drawn_created(f: &mut Fixture) -> Option<(f32, String)> {
    f.cx.update(|_, cx| {
        let state = f.picker.read(cx).browse.listing.read(cx).drawn();
        let cell = state.drawn.layout.cell(Column::Created)?;
        assert_eq!(state.header.drawn.layout, state.drawn.layout);
        let row = state.visible()[0].prepared.as_ref()?;
        assert_eq!(row.created.line().len, row.created_text.len());
        assert!(f32::from(row.created.line().width) <= cell.width);
        Some((cell.width, row.created_text.clone()))
    })
}

#[gpui::test]
fn picker_header_menu_toggles_created_and_persists_columns(cx: &mut TestAppContext) {
    let mut f = fixture(cx, r#"{"folder":"/d/sub"}"#, None);
    f.cx.simulate_resize(gpui::size(px(1100.), px(700.)));
    answer_with_birth(&mut f, 1);
    let (writes, queue) = std::sync::mpsc::channel();
    let (updates, incoming) = async_channel::unbounded();
    f.update(|picker, cx| {
        picker.watch_settings(
            Worker {
                writes,
                updates: incoming,
            },
            cx,
        )
    });
    let initial = flea::uistate::from_file(r#"{"columns":["name","size","date","kind"]}"#);
    f.update(|picker, cx| picker.apply_settings(&initial, cx));
    f.cx.run_until_parked();
    assert!(drawn_created(&mut f).is_none());

    let at = open_created_menu(&mut f, "Show Created");
    f.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    f.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    f.cx.run_until_parked();
    let (revision, patch, _) = queue.try_recv().unwrap();
    assert_eq!(
        patch,
        Json::Obj(vec![(
            "columns".into(),
            Json::Arr(vec![
                Json::Str("name".into()),
                Json::Str("size".into()),
                Json::Str("date".into()),
                Json::Str("created".into()),
                Json::Str("kind".into()),
            ])
        )])
    );
    let compact = drawn_created(&mut f).expect("Created column is drawn");
    assert_eq!(compact.1.len(), 10);

    let full_time = flea::uistate::from_file(
        r#"{"pickerModifiedTime":true,"columns":["name","size","date","created","kind"]}"#,
    );
    updates
        .try_send(Update::Loaded {
            document: full_time,
            through: revision,
            saved: true,
        })
        .unwrap();
    f.cx.run_until_parked();
    let full = drawn_created(&mut f).expect("Created column widens with modified time");
    assert!(full.0 > compact.0);
    assert_eq!(full.1.len(), 16);

    let at = open_created_menu(&mut f, "Hide Created");
    f.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    f.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    f.cx.run_until_parked();
    let (_, patch, _) = queue.try_recv().unwrap();
    assert_eq!(
        patch.get("columns"),
        Some(&Json::Arr(vec![
            Json::Str("name".into()),
            Json::Str("size".into()),
            Json::Str("date".into()),
            Json::Str("kind".into()),
        ]))
    );
    assert!(drawn_created(&mut f).is_none());
}

#[gpui::test]
fn picker_created_title_tap_and_s_key_sort_by_btime_and_drop_when_narrow(cx: &mut TestAppContext) {
    let mut f = fixture(cx, r#"{"folder":"/d/sub"}"#, None);
    f.cx.simulate_resize(gpui::size(px(1100.), px(700.)));
    answer_with_birth(&mut f, 1);
    let enabled = flea::uistate::from_file(r#"{"columns":["name","size","date","created"]}"#);
    f.update(|picker, cx| picker.apply_settings(&enabled, cx));
    f.cx.run_until_parked();

    let titles = f.cx.update(|_, cx| {
        let picker = f.picker.read(cx);
        super::super::geometry::Live { picker, cx }.controls()
    });
    assert!(
        titles.contains(r#""Created""#),
        "Created is a drawn control: {titles}"
    );

    let from = f.listing.sent().len();
    let at = title(&mut f, Some(Column::Created));
    f.cx.simulate_click(at, Modifiers::none());
    f.cx.run_until_parked();
    let line = f.listing.sent()[from..]
        .iter()
        .rev()
        .find(|line| line.contains(r#""c":"list""#))
        .cloned()
        .unwrap_or_default();
    assert!(
        line.contains(r#""by":"btime","desc":true"#),
        "Created title sorts descending by btime: {line}"
    );
    answer(&mut f, 2);

    let from = f.listing.sent().len();
    let at = title(&mut f, Some(Column::Created));
    f.cx.simulate_click(at, Modifiers::none());
    f.cx.run_until_parked();
    let line = f.listing.sent()[from..]
        .iter()
        .rev()
        .find(|line| line.contains(r#""c":"list""#))
        .cloned()
        .unwrap_or_default();
    assert!(
        line.contains(r#""by":"btime","desc":false"#),
        "Created second tap reverses: {line}"
    );
    answer(&mut f, 3);

    // s cycles through btime when Created is shown: btime -> name -> size -> mtime -> btime.
    let focus = f.read(|picker| picker.focus.clone());
    f.cx.update(|window, cx| window.focus(&focus, cx));
    let mut seq = Vec::new();
    for step in 4..=7 {
        f.cx.simulate_keystrokes("s");
        f.cx.run_until_parked();
        let order = f.update(|picker, cx| picker.browse.listing.read(cx).drawn().view.order);
        seq.push((order.key, order.desc));
        answer(&mut f, step);
    }
    assert_eq!(
        seq,
        vec![
            ("name", false),
            ("size", true),
            ("mtime", true),
            ("btime", true),
        ]
    );

    f.cx.simulate_resize(gpui::size(px(620.), px(700.)));
    f.cx.update(|_, cx| {
        let state = f.picker.read(cx).browse.listing.read(cx).drawn();
        let names = state.drawn.layout.names();
        let list_w = f32::from(state.drawn.bounds.size.width);
        assert_eq!(state.header.drawn.layout, state.drawn.layout);
        assert!(
            !state.drawn.layout.shown(Column::Created),
            "Created drops first (list_w={list_w}, names={names})"
        );
        assert!(
            state.drawn.layout.shown(Column::Date),
            "Date stays while Created dropped (list_w={list_w}, names={names})"
        );
        assert!(state.drawn.layout.name.width > 0.);
    });
}
