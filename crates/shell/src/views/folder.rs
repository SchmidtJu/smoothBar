//! A folder of the bar: a column of its apps, and the field for its name.
use crate::state::*;
use crate::ui::*;
use smooth_compose::Bulge;
use smooth_core::i18n::{plural, tr};
use smooth_core::rect;

const PAD: f32 = 7.0;
const CELL: f32 = 44.0;
pub const RENAME: (f32, f32) = (260.0, 62.0);

fn apps<'a>(st: &'a State, id: &str) -> &'a [String] {
    st.cfg.bar.folders.get(id).map_or(&[], |f| &f.apps)
}
/// How far from the pointer icons still grow, as among the apps on the bar.
pub fn reach(st: &State) -> f32 {
    CELL * if st.cfg.bar.magnify_beside { 2.2 } else { 1.0 }
}
/// How large an icon gets: no wider than the list, which cuts it off.
pub fn magnified(st: &State) -> f32 {
    let b = &st.cfg.bar;
    b.growth.min((CELL + 2.0 * PAD) / b.icon_size)
}
/// How both sides rise around the app under the pointer: as far as that one grows, so it keeps its margin.
pub fn bulge(st: &State) -> Option<Bulge> {
    let b = &st.cfg.bar;
    let rise = (b.icon_size * (magnified(st) - 1.0) / 2.0).round();
    // The last bit of a round corner is as good as straight.
    (b.magnify && b.bulge).then_some(Bulge {
        column: true,
        rise,
        half: super::bar::slope(st, CELL, b.icon_size * magnified(st)),
        first: PAD + CELL / 2.0,
        corner: 0.7 * super::radius(st, &What::Folder(String::new()), (0.0, 0.0)),
    })
}
fn total(st: &State, id: &str) -> f32 {
    apps(st, id).len().max(1) as f32 * CELL + 2.0 * PAD
}
pub fn size(st: &State, ctx: Ctx, id: &str) -> (f32, f32) {
    (CELL + 2.0 * PAD, total(st, id).min(ctx.h - 90.0))
}
pub fn draw(ui: &mut Ui, id: &str) {
    // The margin is part of the list, or it would cut off an icon that grows into it.
    ui.out.body = Some((ui.p.area(), total(ui.st, id)));
}
pub fn body(ui: &mut Ui, id: &str) {
    let (st, c, icon) = (ui.st, ui.c, ui.st.cfg.bar.icon_size);
    let mut a = ui.p.area().inset(PAD, PAD);
    for app in apps(st, id) {
        let r = a.cut_top(CELL).inset(2.0, 2.0);
        let name = st.app_name(app);
        let task = st.tasks.iter().find(|t| t.id == *app && !t.windows.is_empty());
        let open = task.map_or(String::new(), |t| format!(", {}", plural(t.windows.len() as u64, "window", "windows")));
        let s = ui.spot(r, &format!("{name}{open}"), 13.0, Act::App(app.clone()));
        s.alt = Act::Open(What::Menu(Menu::App(app.clone())));
        s.tip = Some(name);
        s.drag = Some(app.clone());
        s.pic = s.drag.clone();
        let draw = ui.face(app);
        ui.out.sprites.push(Sprite { key: app.clone(), r: r.center(icon, icon), draw, badge: task.and_then(|t| st.badge(t)), magnify: true });
        if let Some(t) = task {
            let col = if st.alert(t) { c.warn } else { c.accent };
            ui.out.sprites.push(Sprite { key: format!("dot:{app}"), r: rect(r.cx() - 3.0, r.bottom() - 2.0, 6.0, 3.0), draw: Drawn::Dot(col), magnify: false, badge: None });
        }
    }
}
pub fn rename(ui: &mut Ui) {
    let a = ui.p.area().inset(12.0, 12.0);
    ui.field(a, Field::Folder, tr("Name of the folder"), Some(g::FOLDER), 14.0);
}
