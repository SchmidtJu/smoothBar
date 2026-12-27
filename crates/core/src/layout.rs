//! Where the islands go: side by side, in the middle of the screen and at its two ends.

use crate::{rect, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// The part of a screen an island belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Left,
    Middle,
    Right,
}

/// Where the three groups begin. `sums` are their widths, with a gap for every island.
fn starts(sums: [f32; 3], width: f32, gap: f32, margin: f32) -> [f32; 3] {
    let right = (width - margin - sums[2] + gap).floor();
    // Centred on the screen, unless a group at the side needs the room.
    let middle = ((width - sums[1] + gap) / 2.0).round().min(right - sums[1]).max(margin + sums[0]);
    [margin, middle, right]
}

/// The islands at the left end, in the middle and at the right end, each group side by side.
pub fn row<K: Copy>(groups: [&[Item<K>]; 3], width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let at = starts(groups.map(|g| g.iter().map(|i| i.w + gap).sum()), width, gap, margin);
    let mut out = vec![];
    for (g, mut x) in groups.into_iter().zip(at) {
        for i in g {
            out.push(Placed { kind: i.kind, x, w: i.w });
            x += i.w + gap;
        }
    }
    out
}

/// The zone an island is dropped in at `x`: they meet halfway between the groups. `sums` as in `starts`,
/// but without that island, or the border would move as soon as it is crossed.
pub fn zone_at(x: f32, sums: [f32; 3], width: f32, gap: f32, margin: f32) -> Zone {
    let [left, middle, right] = starts(sums, width, gap, margin);
    match x {
        _ if x < (left + sums[0] - gap + middle) / 2.0 => Zone::Left,
        _ if x > (middle + sums[1] - gap + right) / 2.0 => Zone::Right,
        _ => Zone::Middle,
    }
}

/// One island of a row takes a different width and the others make room for it, as far as they are in the way. `hold` says which
/// point of it stays where it was: 0 is the left edge, 1 the right one. Who no longer fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[Placed<K>], who: K, w: f32, hold: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.kind == who) else { return row.to_vec() };
    let (old, last) = (row[at], (width - margin - w).max(margin));
    let new = Placed { x: (old.x + (old.w - w) * hold).round().clamp(margin, last), w, ..old };
    let mut out = vec![new];
    let mut x = new.x;
    for p in row[..at].iter().rev() {
        x = (x - gap - p.w).min(p.x);
        if x < margin {
            break;
        }
        out.insert(0, Placed { x, ..*p });
    }
    let mut next = new.x + new.w + gap;
    for p in &row[at + 1..] {
        let x = next.max(p.x);
        if x + p.w > width - margin {
            break;
        }
        out.push(Placed { x, ..*p });
        next = x + p.w + gap;
    }
    out
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

/// The thing whose middle is within `reach` of a point: something let go of there goes into it, not beside it.
pub fn over(centres: &[f32], x: f32, reach: f32) -> Option<usize> {
    centres.iter().position(|c| (c - x).abs() <= reach)
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Put `who` right before `next`, or last. Where only the things in `shown` can be seen, nothing changes
/// as long as `who` keeps its neighbour among them.
pub fn move_before<T: Copy + PartialEq>(order: &[T], shown: &[T], who: T, next: Option<T>) -> Vec<T> {
    let mut v = order.to_vec();
    if order.iter().skip_while(|o| **o != who).skip(1).find(|o| shown.contains(o)).copied() != next {
        v.retain(|o| *o != who);
        let at = next.and_then(|k| v.iter().position(|o| *o == k)).unwrap_or(v.len());
        v.insert(at, who);
    }
    v
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Tight bounding box `(x, y, w, h)` covering `boxes`, clamped to `0..w` and `0..h`.
/// Empty input yields `(0, 0, 1, 1)` so an input window stays tiny and never spans the screen.
pub fn input_bounds(boxes: &[(i32, i32, i32, i32, i32)], w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (w.max(0), h.max(0));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(l, t, r, b, _) in boxes {
        let (l, t, r, b) = (l.clamp(0, mw), t.clamp(0, mh), r.clamp(0, mw), b.clamp(0, mh));
        if r > l && b > t {
            min_x = min_x.min(l);
            min_y = min_y.min(t);
            max_x = max_x.max(r);
            max_y = max_y.max(b);
        }
    }
    if min_x < max_x && min_y < max_y {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    } else {
        (0, 0, 1, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn into_a_folder_or_past_it() {
        // Three places, 42 apart; the first is dragged to the right, over the second.
        let c = [21.0, 63.0, 105.0];
        assert_eq!((over(&c[1..2], 45.0, 12.0), drop_index(&c, 0, 45.0)), (None, 0));
        assert_eq!(over(&c[1..2], 52.0, 12.0), Some(0));
        assert_eq!(over(&c[1..2], 74.0, 12.0), Some(0));
        assert_eq!((over(&c[1..2], 76.0, 12.0), drop_index(&c, 0, 76.0)), (None, 1));
        // They have changed places, and it stays that way.
        assert_eq!((over(&c[..1], 76.0, 12.0), drop_index(&c, 1, 76.0)), (None, 1));
    }
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    fn mid(items: &[Item<char>], width: f32) -> Vec<Placed<char>> {
        row([&[], items, &[]], width, 8.0, 8.0)
    }
    fn even(p: &[Placed<char>]) -> bool {
        p.windows(2).all(|w| (w[1].x - w[0].x - w[0].w - 8.0).abs() < 1e-3)
    }
    #[test]
    fn the_row_is_centred_whatever_is_in_it() {
        for items in [vec![it('p', 230.0)], vec![it('s', 232.0), it('p', 230.0), it('a', 346.0), it('i', 96.0)], vec![it('p', 200.0), it('a', 300.0)]] {
            let p = mid(&items, 1920.0);
            let last = p.last().unwrap();
            assert!(even(&p) && p.len() == items.len(), "{p:?}");
            assert!((p[0].x - (1920.0 - last.x - last.w)).abs() <= 1.0, "{p:?}");
        }
    }
    #[test]
    fn neighbours_step_back_from_the_one_that_grows() {
        let r = mid(&[it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1200.0);
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert!(even(&p) && p.len() == 3);
        assert_eq!(p[1].x + 200.0, r[1].x + 100.0, "it stays over the same place");
        // The one at the end grows outwards and nobody has to move.
        let p = grow(&r, 's', 300.0, 1.0, 1200.0, 8.0, 8.0);
        assert_eq!((p[0].x + p[0].w, p[1], p[2]), (r[0].x + r[0].w, r[1], r[2]));
    }
    #[test]
    fn what_grows_stays_on_the_screen() {
        let r = mid(&[it('w', 100.0), it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1000.0);
        let p = grow(&r, 's', 400.0, 1.0, 1000.0, 8.0, 8.0);
        assert_eq!(p[0], Placed { kind: 's', x: 8.0, w: 400.0 });
        assert!(even(&p) && p.last().unwrap().x + p.last().unwrap().w <= 992.0);
        assert_eq!(p.iter().map(|p| p.kind).collect::<String>(), "spa", "the outermost gives way");
    }
    #[test]
    fn groups_at_the_sides_leave_the_middle_alone_while_they_can() {
        let xs = |p: &[Placed<char>]| p.iter().map(|p| p.x).collect::<Vec<_>>();
        let (l, m, r) = ([it('l', 100.0)], [it('p', 200.0), it('a', 192.0)], [it('i', 92.0), it('s', 200.0)]);
        assert_eq!(xs(&row([&l, &m, &r], 1100.0, 8.0, 8.0)), [8.0, 350.0, 558.0, 792.0, 892.0]);
        // Too little room on the right, so the middle moves over, and no further than the left lets it.
        assert_eq!(xs(&row([&l, &m, &r], 900.0, 8.0, 8.0)), [8.0, 184.0, 392.0, 592.0, 692.0]);
        assert_eq!(xs(&row([&l, &m, &r], 824.0, 8.0, 8.0)), [8.0, 116.0, 324.0, 516.0, 616.0]);
    }
    #[test]
    fn who_is_not_in_the_way_of_a_panel_stays() {
        let v = row([&[it('l', 100.0)], &[it('p', 200.0)], &[it('i', 92.0), it('s', 200.0)]], 1400.0, 8.0, 8.0);
        let p = grow(&v, 's', 400.0, 1.0, 1400.0, 8.0, 8.0);
        assert_eq!((p[0], p[1]), (v[0], v[1]));
        assert_eq!((p[2].x, p[3].x + p[3].w), (892.0, 1392.0));
        let p = grow(&v, 'l', 400.0, 0.0, 1400.0, 8.0, 8.0);
        assert_eq!((p[0].x, &p[1..]), (8.0, &v[1..]));
    }
    #[test]
    fn zones_meet_halfway_between_the_groups() {
        // The middle takes 300 to 700.
        let at = |x, l, r| zone_at(x, [l, 408.0, r], 1000.0, 8.0, 8.0);
        assert_eq!([145.0, 155.0, 845.0, 855.0].map(|x| at(x, 0.0, 0.0)), [Zone::Left, Zone::Middle, Zone::Middle, Zone::Right]);
        assert_eq!([195.0, 210.0, 790.0, 805.0].map(|x| at(x, 100.0, 100.0)), [Zone::Left, Zone::Middle, Zone::Middle, Zone::Right]);
        // The edge always counts, and so does a middle with nothing in it.
        assert_eq!([0.0, 999.0].map(|x| zone_at(x, [0.0, 992.0, 0.0], 1000.0, 8.0, 8.0)), [Zone::Left, Zone::Right]);
        assert_eq!([100.0, 500.0, 900.0].map(|x| zone_at(x, [0.0; 3], 1000.0, 8.0, 8.0)), [Zone::Left, Zone::Middle, Zone::Right]);
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
    #[test]
    fn what_a_screen_leaves_out_stays_where_it_is() {
        let all = [1, 2, 3, 4];
        assert_eq!(move_before(&all, &all, 2, Some(4)), [1, 3, 2, 4]);
        assert_eq!(move_before(&all, &all, 2, None), [1, 3, 4, 2]);
        assert_eq!(move_before(&all, &[2], 2, None), all, "alone it has nowhere to go");
        assert_eq!(move_before(&all, &[2, 4], 2, Some(4)), all);
        assert_eq!(move_before(&all, &[2, 4], 4, Some(2)), [1, 4, 2, 3]);
    }
    #[test]
    fn input_bounds_tightly_wraps_active_regions() {
        assert_eq!(input_bounds(&[], 1920, 1080), (0, 0, 1, 1));
        assert_eq!(input_bounds(&[(500, 500, 500, 520, 0), (-50, -50, -10, -10, 0)], 1920, 1080), (0, 0, 1, 1));
        let bar_and_panel = [(400, 1020, 1520, 1080, 20), (760, 420, 1160, 1020, 24)];
        let b = input_bounds(&bar_and_panel, 1920, 1080);
        assert_eq!(b, (400, 420, 1120, 660));
        assert!(b.2 < 1920 && b.3 < 1080);
        assert_eq!(input_bounds(&[(-40, 1030, 2000, 1120, 18)], 1920, 1080), (0, 1030, 1920, 50));
    }
}
