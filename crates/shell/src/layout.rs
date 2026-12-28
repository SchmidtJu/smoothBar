//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island};
use smooth_core::layout::{fit_apps, grow, row, Item, Placed, Zone};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar.
pub fn strip(st: &State) -> f32 {
    bar::thickness(st) + MARGIN * 2.0 - 4.0
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let zones = st.zones(ctx.monitor);
    let mut order = zones.all();
    order.retain(|i| st.cfg.bar.order.contains(i));
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    // An island that is not wanted here still comes for as long as its panel is open.
    let monitor = ctx.monitor;
    let here = |i: Island| st.shows(i, monitor) || grown.is_some_and(|g| g.0 == i);
    // News does not move a panel that is open.
    let face = |i: Island| if grown.is_some_and(|g| g.0 == i) { i } else { st.face(i, monitor) };
    let mut items: Vec<_> = order.iter().filter(|i| here(**i)).map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, face(*i)).0 } }).collect();
    // Keep the user's position in the order even when all favourite apps are closed, or no player is open.
    items.retain(|i| !matches!(i.kind, Island::Tray | Island::Media) || i.w > 0.0);
    // The apps take what the others leave.
    let n = if here(Island::Apps) { st.tasks_on(monitor).len() } else { 0 };
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let (least, room) = (2.0 * bar::ends(st) + bar::slot(st), ctx.w - MARGIN * 2.0 - others);
        ctx.apps = fit_apps(n, bar::slot(st), least, room);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    let [left, middle, right] = [Zone::Left, Zone::Middle, Zone::Right].map(|z| items.iter().filter(|i| zones.of(i.kind) == z).copied().collect::<Vec<_>>());
    let mut placed = row([&left, &middle, &right], ctx.w, GAP, MARGIN);
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill. At an end of the screen
        // it opens inwards, where the room is.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match (zones.of(i), at.cmp(&mid)) {
            (Zone::Left, _) | (Zone::Middle, Ordering::Greater) => 0.0,
            (Zone::Middle, Ordering::Equal) => 0.5,
            (Zone::Right, _) | (Zone::Middle, Ordering::Less) => 1.0,
        };
        placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
    }
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let half = bar::thickness(st) / 2.0;
    let line = if bottom { ctx.h - MARGIN - half } else { MARGIN + half };
    let place = |p: Placed<Island>| {
        let rest = bar::rest_height(st, face(p.kind));
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ if face(p.kind) == Island::Pill => bar::pill_height(st),
            _ => rest,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

/// How much further than usual an app reaches from the edge while the pointer is on it.
pub fn rise(st: &State) -> f32 {
    let b = &st.cfg.bar;
    if b.magnify {
        (b.icon_size * (b.magnify_percent as f32 / 100.0 - 1.0)).round()
    } else {
        0.0
    }
}
/// Keep the whole row clear, even when a notification makes the pill taller.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let gap = 6.0 + rise(st).max(4.0);
    let thick = bar::thickness(st);
    let pill = (thick - bar::rest_height(st, Island::Pill)) / 2.0 + bar::pill_height(st);
    let inset = MARGIN + thick.max(pill) + gap;
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let thick = MARGIN + bar::thickness(st);
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(ctx.h - thick + 3.0) - gap - s.1 } else { from.bottom().max(thick - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// To the right of `from`, or to its left where there is no room.
pub fn beside(ctx: Ctx, from: Rect, s: (f32, f32)) -> Rect {
    const GAP: f32 = 14.0;
    let right = from.right() + GAP;
    let x = if right + s.0 <= ctx.w - MARGIN { right } else { (from.x - GAP - s.0).max(MARGIN) };
    rect(x, (from.cy() - s.1 / 2.0).clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let (bottom, strip) = (st.cfg.bar.edge == Edge::Bottom, strip(st));
    if if bottom { y > ctx.h - strip } else { y < strip } {
        return above(st, ctx, rect(x, if bottom { ctx.h - strip } else { strip }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Pill;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        (Ctx { apps: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn a_name_beside_an_icon_stays_on_the_screen() {
        let (ctx, _) = screen(1920.0, 1080.0);
        for x in [8.0, 900.0, 1870.0] {
            let from = rect(x, 700.0, 40.0, 40.0);
            let r = beside(ctx, from, (180.0, 30.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.cy() == from.cy());
            assert!(r.x > from.right() || r.right() < from.x);
        }
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
    }

    fn song(title: &str, artist: &str) -> smooth_platform::media::Track {
        smooth_platform::media::Track {
            app: "player".into(),
            title: title.into(),
            artist: artist.into(),
            cover: None,
            playing: true,
            position: 0.0,
            duration: 214.0,
            at: std::time::Instant::now(),
            can_next: true,
            can_prev: true,
            can_seek: true,
            sources: 1,
        }
    }
    #[test]
    fn media_is_there_while_a_player_is() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let without = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.order.push(Island::Media);
        assert_eq!(islands(&st, &sh, &mut ctx, None), without, "nothing is playing");
        st.track = Some(song("Northern Lights", "The Quiet Hours"));
        let playing = islands(&st, &sh, &mut ctx, None);
        assert!(playing.iter().any(|(i, r)| *i == Island::Media && r.w > 0.0));
        assert_eq!(st.pill(), Pill::Idle);
        st.track.as_mut().unwrap().playing = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), playing, "it stays while paused");
        assert_eq!(st.pill(), Pill::Idle);
        st.track = Some(song(&"W".repeat(200), ""));
        let w = bar::size(&st, &sh, ctx, Island::Media).0;
        assert!(w > 0.0 && w <= 344.0, "{w}");
        st.cfg.bar.order.retain(|i| *i != Island::Media);
        assert_eq!(st.pill(), Pill::Media);
    }

    #[test]
    fn other_screens_leave_out_what_only_the_main_one_shows() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let all = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.main_only = Island::ALL.iter().copied().filter(|i| *i != Island::Apps).collect();
        assert_eq!(islands(&st, &sh, &mut ctx, None), all, "the main screen keeps everything");
        st.main = 1;
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!(v.iter().map(|i| i.0).collect::<Vec<_>>(), [Island::Apps]);
        assert!((v[0].1.cx() - ctx.w / 2.0).abs() <= 1.0, "{v:?}");
        // Start opens there all the same.
        let v = islands(&st, &sh, &mut ctx, Some((Island::Pill, (456.0, 700.0))));
        assert_eq!(v.iter().map(|i| i.0).collect::<Vec<_>>(), [Island::Pill, Island::Apps]);
        assert_eq!((v[0].1.w, v[0].1.h), (456.0, 700.0));
        st.cfg.bar.main_only = Island::ALL.to_vec();
        assert!(islands(&st, &sh, &mut ctx, None).is_empty());
    }

    #[test]
    fn the_clock_makes_room_for_what_is_new() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0)] {
            for (edge, end) in [(Edge::Bottom, false), (Edge::Bottom, true), (Edge::Top, false), (Edge::Top, true)] {
                let (mut ctx, mut st) = screen(w, h);
                st.cfg.bar.edge = edge;
                st.cfg.bar.order.push(Island::Media);
                st.track = Some(song("Northern Lights", "The Quiet Hours"));
                if end {
                    st.keys = [(0, "a".to_string())].into();
                    let mut z = st.zones(0);
                    z.put(Island::Status, Zone::Right, &[], None);
                    st.cfg.bar.screens.insert("a".into(), z);
                }
                st.cfg.bar.main_pill = false;
                let rest = islands(&st, &sh, &mut ctx, None);
                assert!(rest.iter().all(|i| i.0 != Island::Pill));
                let note = smooth_platform::notify::Note { id: 1, app: "Chat".into(), aumid: String::new(), title: "Anna".into(), body: "See you soon! ".repeat(20), at: 0, face: None, link: None };
                st.toast = Some(crate::state::Toast { note, until: std::time::Instant::now() + std::time::Duration::from_secs(60), to: crate::state::To::Sender });
                let v = islands(&st, &sh, &mut ctx, None);
                let clock = v.iter().find(|i| i.0 == Island::Status).unwrap().1;
                assert_eq!((clock.w, clock.h), bar::size(&st, &sh, ctx, Island::Pill));
                assert!(v.iter().all(|(_, r)| r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN), "{v:?} on {w}x{h}");
                assert!(v.windows(2).all(|p| p[1].1.x >= p[0].1.right() + GAP - 0.5), "{v:?} on {w}");
                if w > 1900.0 {
                    let media = |v: &[(Island, Rect)]| v.iter().find(|i| i.0 == Island::Media).map(|i| (i.1.w, i.1.h));
                    assert!(media(&v).is_some() && media(&v) == media(&rest), "the music stays");
                }
                // An open panel is not pushed about by it.
                let open = Some((Island::Status, (384.0, 500.0)));
                let with = islands(&st, &sh, &mut ctx, open);
                st.toast = None;
                assert_eq!(islands(&st, &sh, &mut ctx, open), with);
                // The other screens keep their pill.
                st.main = 1;
                assert!(islands(&st, &sh, &mut ctx, None).iter().any(|i| i.0 == Island::Pill));
            }
        }
    }

    #[test]
    fn the_clock_can_live_at_the_right_end_of_one_screen() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0)] {
            let (mut ctx, mut st) = screen(w, h);
            st.keys = [(0, "a".to_string()), (1, "b".to_string())].into();
            let plain = islands(&st, &sh, &mut ctx, None);
            let mut z = st.zones(0);
            z.put(Island::Status, Zone::Right, &[], None);
            z.put(Island::Disk, Zone::Left, &[], None);
            st.cfg.bar.screens.insert("a".into(), z);
            for grown in [None, Some((Island::Status, (384.0, 500.0))), Some((Island::Disk, (384.0, 500.0))), Some((Island::Pill, (456.0, 700.0)))] {
                let v = islands(&st, &sh, &mut ctx, grown);
                assert_eq!((v.last().unwrap().0, v.last().unwrap().1.right()), (Island::Status, w - MARGIN), "{grown:?} on {w}");
                assert!(v[0].1.x >= MARGIN && v.windows(2).all(|p| p[1].1.x >= p[0].1.right() + GAP - 0.5), "{v:?} on {w}");
            }
            ctx.monitor = 1;
            st.main = 1;
            assert_eq!(islands(&st, &sh, &mut ctx, None), plain, "the other screen stays as it was");
        }
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn panels_clear_the_largest_app() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        assert_eq!(rise(&st), 10.0);
        use smooth_core::config::Bar;
        let b = &mut st.cfg.bar;
        (b.icon_size, b.magnify_percent) = (Bar::ICON_SIZE_MAX, Bar::MAGNIFY_MAX);
        // From the edge to the far side of the picture, which grows away from the edge.
        let reach = MARGIN + bar::PILL_H / 2.0 + st.cfg.bar.icon_size / 2.0 + 1.0 + rise(&st);
        for edge in [Edge::Bottom, Edge::Top] {
            st.cfg.bar.edge = edge;
            let y = if edge == Edge::Bottom { ctx.h - MARGIN - bar::PILL_H / 2.0 } else { MARGIN + bar::PILL_H / 2.0 };
            let from = rect(900.0, y - 17.0, 38.0, 34.0);
            for r in [popover(&st, ctx, from, (640.0, 500.0)), above(&st, ctx, from, (80.0, 30.0), 9.0 + rise(&st)), above(&st, ctx, from, (58.0, 200.0), (rise(&st) + 9.0).max(10.0))] {
                let near = if edge == Edge::Bottom { ctx.h - r.bottom() } else { r.y };
                assert!(near >= reach, "{r:?} at {edge:?}: {near} < {reach}");
            }
        }
        st.cfg.bar.magnify = false;
        assert_eq!(rise(&st), 0.0);
    }
    #[test]
    fn the_bulge_has_room_beside_the_round_ends() {
        let (_, mut st) = screen(1920.0, 1080.0);
        for b in sizes(&mut st) {
            st.cfg.bar = b;
            for bulge in [bar::bulge(&st), crate::views::folder::bulge(&st).unwrap()] {
                assert!(bulge.first - bulge.corner > 4.0 && bulge.half > bulge.first - bulge.corner && bulge.rise >= 0.0, "{bulge:?}");
            }
        }
    }
    /// The smallest, the usual and the largest sizes, and those that go together worst.
    fn sizes(st: &mut State) -> Vec<smooth_core::config::Bar> {
        let mut all = vec![];
        for apps_height in [36.0, 40.0, 60.0] {
            for island_height in [36.0, 40.0, 60.0] {
                for content_percent in [80, 100, 130] {
                    for (icon_size, app_gap) in [(16.0, 4.0), (26.0, 16.0), (32.0, 4.0), (32.0, 32.0)] {
                        all.push(smooth_core::config::Bar { apps_height, island_height, content_percent, icon_size, app_gap, ..st.cfg.bar.clone() });
                    }
                }
            }
        }
        all
    }
    #[test]
    fn islands_of_any_size_share_a_line_and_stay_on_the_screen() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        assert_eq!((strip(&st), bar::slot(&st), bar::ends(&st)), (58.0, 42.0, 5.0));
        let note = smooth_platform::notify::Note { id: 1, app: "Chat".into(), aumid: String::new(), title: "Anna".into(), body: "See you soon!".into(), at: 0, face: None, link: None };
        let toast = crate::state::Toast { note, until: std::time::Instant::now() + std::time::Duration::from_secs(60), to: crate::state::To::Sender };
        st.cfg.bar.order.push(Island::ShowDesktop);
        for b in sizes(&mut st) {
            st.cfg.bar = b;
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                st.toast = None;
                let row = islands(&st, &sh, &mut ctx, None);
                let line = row[0].1.cy();
                let near = |r: &Rect| if edge == Edge::Bottom { 1080.0 - r.bottom() } else { r.y };
                let far = |r: &Rect| near(r) + r.h;
                for (i, r) in &row {
                    assert!((r.cy() - line).abs() < 0.01 && near(r) >= MARGIN - 0.01 && far(r) <= strip(&st), "{i:?} {r:?}");
                    assert!(*i != Island::ShowDesktop || (r.w - r.h).abs() < 1.0, "{r:?}");
                    let want = if *i == Island::Apps { st.cfg.bar.apps_height } else { st.cfg.bar.island_height };
                    assert!(r.h >= want - 0.01, "{i:?} {r:?}");
                }
                assert!((row.iter().map(|i| near(&i.1)).fold(f32::MAX, f32::min) - MARGIN).abs() < 0.01);
                assert!(row.windows(2).all(|p| p[1].1.x >= p[0].1.right() + GAP - 0.5), "{row:?}");
                st.toast = Some(toast.clone());
                for (_, r) in islands(&st, &sh, &mut ctx, None) {
                    let p = popover(&st, ctx, r, (640.0, 500.0));
                    assert!(near(&p) >= far(&r) + 9.9, "{p:?} {r:?}");
                }
            }
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - MARGIN - bar::PILL_H - 10.0);
        }
    }
    #[test]
    fn the_button_for_the_desktop_goes_to_the_corner() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1536.4, 864.0);
        let before = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.order.push(Island::ShowDesktop);
        let mut after = islands(&st, &sh, &mut ctx, None);
        let (i, r) = after.pop().unwrap();
        assert_eq!((i, r.w, r.h), (Island::ShowDesktop, bar::H, bar::H));
        assert!((ctx.w - MARGIN - 1.0..=ctx.w - MARGIN).contains(&r.right()));
        assert_eq!(after, before, "the others do not make room for it");
        // It gives way to a panel that needs its place.
        for (w, stays) in [(300.0, true), (1500.0, false)] {
            let v = islands(&st, &sh, &mut ctx, Some((Island::Pill, (w, 500.0))));
            assert_eq!(v.iter().any(|(i, _)| *i == Island::ShowDesktop), stays);
        }
        // Anywhere else, and without room to stand apart, it is one of the row.
        st.cfg.bar.order.rotate_right(1);
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!((v[0].0, v[0].1.right() + GAP), (Island::ShowDesktop, v[1].1.x));
        st.cfg.bar.order.rotate_left(1);
        let w = before.last().unwrap().1.right() - before[0].1.x + 2.0 * MARGIN + GAP + bar::H;
        let v = islands(&st, &sh, &mut screen(w, 864.0).0, None);
        assert_eq!(v[v.len() - 2].1.right() + GAP, v[v.len() - 1].1.x);
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        // One that may stand apart from the row has a test of its own.
        st.cfg.bar.order = Island::ALL.iter().copied().filter(|i| *i != Island::ShowDesktop).collect();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
