//! A piece of glass: backdrop, tint, rim, shadow and content that all follow one shape.
//!
//! The shape is five numbers in one property set. Springs run on those numbers inside the
//! compositor, and everything else is an expression of them, so no part can lag behind another.
use crate::effect::Effect;
use crate::gfx::Gfx;
use crate::parts::Lens;
use crate::path::path;
use crate::springs::{run, swing};
use smooth_motion::{Animated, Spring};
use smooth_shapes::color::{Color, Palette};
use smooth_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::{IReference, PropertyValue, TimeSpan};
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

pub fn ui_color(c: Color) -> windows::UI::Color {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    windows::UI::Color { A: q(c.a), R: q(c.r), G: q(c.g), B: q(c.b) }
}
pub fn single(v: f32) -> Result<IReference<f32>> {
    PropertyValue::CreateSingle(v)?.cast()
}
pub fn span(d: Duration) -> TimeSpan {
    TimeSpan { Duration: (d.as_nanos() / 100) as i64 }
}

/// How the glass is made; shared by all pieces on one screen.
#[derive(Clone)]
pub enum Backdrop {
    /// What is behind the window, blurred live by the compositor.
    Live,
    /// The wallpaper, blurred once. Placed at the origin of the overlay.
    Wallpaper(CompositionBrush),
    Solid,
}

pub struct GlassStyle {
    pub backdrop: Backdrop,
    /// None at all, if nobody wants one.
    shadow: Option<CompositionNineGridBrush>,
    shadow_reach: f32,
    /// How far it falls, and which way.
    shadow_drop: (f32, f32),
}

impl GlassStyle {
    /// `round`: 1 for a shadow of round corners, 0 for one of square ones. `way`: where it falls, `(0, 1)` is down.
    pub fn new(gfx: &Rc<Gfx>, backdrop: Backdrop, scale: f32, (strength, round): (f32, f32), way: (f32, f32)) -> Result<GlassStyle> {
        let (reach, corner) = ((34.0 * scale).round(), (22.0 * scale * round).round());
        let make = || -> Result<CompositionNineGridBrush> {
            let inset = reach + corner;
            let n = (inset * 2.0) as u32 + 2;
            let px = shadow_pixels(n, reach, corner, strength);
            let layer = gfx.layer()?;
            layer.paint(n as f32, n as f32, 1.0, |p| p.raw(n, n, &px))?;
            layer.stretch()?;
            let nine = gfx.compositor.CreateNineGridBrush()?;
            nine.SetInsets(inset)?;
            nine.SetSource(layer.brush())?;
            Ok(nine)
        };
        let shadow = if strength > 0.0 { Some(make()?) } else { None };
        let drop = (reach * 0.18).round();
        Ok(GlassStyle { backdrop, shadow, shadow_reach: reach, shadow_drop: (way.0 * drop, way.1 * drop) })
    }
}

fn shadow_pixels(n: u32, reach: f32, corner: f32, strength: f32) -> Vec<u8> {
    let half = n as f32 / 2.0;
    let edge = half - reach;
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let (px, py) = ((x as f32 + 0.5 - half).abs(), (y as f32 + 0.5 - half).abs());
            let (qx, qy) = (px - edge + corner, py - edge + corner);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner;
            // A wide soft fall-off plus a tight contact shadow.
            let soft = (1.0 - (d / reach + 0.12).clamp(0.0, 1.0)).powi(3) * 0.62;
            let tight = (1.0 - (d / (reach * 0.22)).clamp(0.0, 1.0)).powi(2) * 0.30;
            let a = ((soft + tight) * strength).clamp(0.0, 1.0);
            out.extend_from_slice(&[0, 0, 0, (a * 255.0).round() as u8]);
        }
    }
    out
}

/// Where a piece of glass is, in physical pixels of its overlay. `ax`/`ay` say which point of it
/// stays put while it grows: `(0.5, 1.0)` is the middle of the bottom edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub rect: Rect,
    pub radius: f32,
}

/// How the edge of the glass rises around the pointer, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bulge {
    /// Both long sides of upright glass rise, not the one edge of a bar.
    pub column: bool,
    pub rise: f32,
    /// From its middle to where the edge is flat again.
    pub half: f32,
    /// How close its middle comes to either end of the glass, and how close its slopes do.
    pub first: f32,
    pub corner: f32,
}

pub struct Glass {
    gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    props: CompositionPropertySet,
    backdrop: SpriteVisual,
    tint: SpriteVisual,
    /// Hardly a trace of white, and only while the glass is drawn anew.
    veil: SpriteVisual,
    shadow: SpriteVisual,
    rim: ShapeVisual,
    /// Clipped to the shape; its origin is the overlay's origin.
    pub content: ContainerVisual,
    /// Not clipped; its origin is the overlay's origin too.
    pub above: ContainerVisual,
    anchor: Cell<(f32, f32)>,
    values: RefCell<[Animated; 5]>,
    visible: Cell<bool>,
    pressed: Cell<bool>,
    bare: Cell<bool>,
    lifted: Cell<(f32, f32)>,
    /// The backdrop is a picture as large as the screen.
    wallpaper: Cell<bool>,
    fade_until: Cell<Option<Instant>>,
    /// Blurs what other glass of the same window shows underneath.
    frost: RefCell<Option<SpriteVisual>>,
    /// The numbers stay with it: animations end with the last hold on what they move.
    bulge: RefCell<Option<(ContainerVisual, CompositionPropertySet)>>,
}

const NAMES: [&HSTRING; 5] = [h!("px"), h!("py"), h!("w"), h!("h"), h!("r")];

impl Glass {
    pub fn new(gfx: &Rc<Gfx>, overlay: (f32, f32)) -> Result<Glass> {
        let c = &gfx.compositor;
        let props = c.CreatePropertySet()?;
        for n in NAMES.iter().chain(&[h!("ax"), h!("ay")]) {
            props.InsertScalar(n, 0.0)?;
        }
        let expr = |e: &HSTRING| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(e)?;
            x.SetReferenceParameter(h!("g"), &props)?;
            Ok(x)
        };
        const POS: &str = "Vector2(g.px - g.w * g.ax, g.py - g.h * g.ay)";
        let pos2 = expr(&HSTRING::from(POS))?;
        let pos3 = expr(&HSTRING::from("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?;
        let size = expr(h!("Vector2(g.w, g.h)"))?;
        let radius = expr(h!("Vector2(Min(g.r, Min(g.w, g.h) / 2), Min(g.r, Min(g.w, g.h) / 2))"))?;

        let geo = c.CreateRoundedRectangleGeometry()?;
        geo.StartAnimation(h!("Offset"), &pos2)?;
        geo.StartAnimation(h!("Size"), &size)?;
        geo.StartAnimation(h!("CornerRadius"), &radius)?;

        let root = c.CreateContainerVisual()?;
        let shadow = c.CreateSpriteVisual()?;
        let body = c.CreateContainerVisual()?;
        body.SetSize(Vector2 { X: overlay.0, Y: overlay.1 })?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
        let (backdrop, tint, veil) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
        veil.SetBrush(&c.CreateColorBrushWithColor(windows::UI::Color { A: 1, R: 255, G: 255, B: 255 })?)?;
        veil.SetOpacity(0.0)?;
        for v in [&backdrop, &tint, &veil] {
            v.StartAnimation(h!("Offset"), &pos3)?;
            v.StartAnimation(h!("Size"), &size)?;
            body.Children()?.InsertAtTop(v)?;
        }
        let content = c.CreateContainerVisual()?;
        body.Children()?.InsertAtTop(&content)?;
        let above = c.CreateContainerVisual()?;

        let rim = c.CreateShapeVisual()?;
        rim.SetSize(Vector2 { X: overlay.0, Y: overlay.1 })?;
        let line = c.CreateRoundedRectangleGeometry()?;
        line.StartAnimation(h!("Offset"), &expr(h!("Vector2(g.px - g.w * g.ax + 0.5, g.py - g.h * g.ay + 0.5)"))?)?;
        line.StartAnimation(h!("Size"), &expr(h!("Vector2(Max(g.w - 1, 0), Max(g.h - 1, 0))"))?)?;
        line.StartAnimation(h!("CornerRadius"), &expr(h!("Vector2(Max(Min(g.r, Min(g.w, g.h) / 2) - 0.5, 0), Max(Min(g.r, Min(g.w, g.h) / 2) - 0.5, 0))"))?)?;
        let shape = c.CreateSpriteShapeWithGeometry(&line)?;
        shape.SetStrokeThickness(1.0)?;
        rim.Shapes()?.Append(&shape)?;

        let kids = root.Children()?;
        kids.InsertAtTop(&shadow)?;
        kids.InsertAtTop(&body)?;
        kids.InsertAtTop(&rim)?;
        kids.InsertAtTop(&above)?;
        root.SetIsVisible(false)?;
        Ok(Glass {
            gfx: gfx.clone(),
            root,
            props,
            backdrop,
            tint,
            veil,
            shadow,
            rim,
            content,
            above,
            anchor: Cell::new((0.0, 0.0)),
            values: RefCell::new([Animated::new(0.0); 5]),
            visible: Cell::new(false),
            pressed: Cell::new(false),
            bare: Cell::new(false),
            lifted: Cell::new((0.0, 0.0)),
            wallpaper: Cell::new(false),
            fade_until: Cell::new(None),
            frost: RefCell::new(None),
            bulge: RefCell::new(None),
        })
    }

    /// For glass that lies on other glass. The live backdrop only knows what is behind the window, so
    /// without this the text underneath would shine through. Call it before `style`.
    pub fn over(&self) -> Result<()> {
        let v = self.gfx.compositor.CreateSpriteVisual()?;
        v.StartAnimation(h!("Offset"), &self.expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
        v.StartAnimation(h!("Size"), &self.expr(h!("Vector2(g.w, g.h)"))?)?;
        self.backdrop.Parent()?.Children()?.InsertAbove(&v, &self.backdrop)?;
        self.frost.replace(Some(v));
        Ok(())
    }
    /// A formula in which `g` is the shape.
    fn expr(&self, e: &HSTRING) -> Result<ExpressionAnimation> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(e)?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        Ok(x)
    }

    pub fn style(&self, s: &GlassStyle, p: &Palette) -> Result<()> {
        let c = &self.gfx.compositor;
        match &s.backdrop {
            Backdrop::Live => {
                if let Ok(behind) = c.CreateHostBackdropBrush() {
                    // Raw blur washes colours out; put some life back.
                    let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
                    let fx = Effect::saturation(src.cast::<IGraphicsEffectSource>()?, if p.dark { 1.55 } else { 1.35 });
                    let brush = c.CreateEffectFactory(&fx)?.CreateBrush()?;
                    brush.SetSourceParameter(h!("behind"), &behind)?;
                    self.backdrop.SetBrush(&brush)?;
                } else {
                    self.backdrop.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid))?)?;
                }
            }
            Backdrop::Wallpaper(b) => self.backdrop.SetBrush(b)?,
            Backdrop::Solid => self.backdrop.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid))?)?,
        }
        if let Some(f) = &*self.frost.borrow() {
            let live = matches!(s.backdrop, Backdrop::Live);
            if live {
                let src = CompositionEffectSourceParameter::Create(h!("below"))?;
                let brush = c.CreateEffectFactory(&Effect::blur(src.cast::<IGraphicsEffectSource>()?, s.shadow_reach * 0.6))?.CreateBrush()?;
                brush.SetSourceParameter(h!("below"), &c.CreateBackdropBrush()?)?;
                f.SetBrush(&brush)?;
            }
            f.SetIsVisible(live)?;
        }
        // The wallpaper is drawn as if the sprite were the whole screen.
        let expr = |e: &HSTRING| self.expr(e);
        self.wallpaper.set(matches!(s.backdrop, Backdrop::Wallpaper(_)));
        if self.wallpaper.get() {
            self.backdrop.StopAnimation(h!("Offset"))?;
            self.backdrop.StopAnimation(h!("Size"))?;
            self.backdrop.SetOffset(Vector3::default())?;
            self.backdrop.SetSize(self.rim.Size()?)?;
        } else {
            self.backdrop.StartAnimation(h!("Offset"), &expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
            self.backdrop.StartAnimation(h!("Size"), &expr(h!("Vector2(g.w, g.h)"))?)?;
        }
        let tint = c.CreateLinearGradientBrush()?;
        tint.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        tint.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(p.tint.0))?)?;
        tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(p.tint.1))?)?;
        self.tint.SetBrush(&tint)?;

        let rim = c.CreateLinearGradientBrush()?;
        rim.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        rim.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        rim.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(p.rim.0))?)?;
        rim.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(p.rim.1))?)?;
        let line = self.rim.Shapes()?.GetAt(0)?.cast::<CompositionSpriteShape>()?;
        line.SetStrokeBrush(&rim)?;
        line.SetStrokeThickness(if p.edge.is_some() { 2.0 } else { 1.0 })?;

        let Some(shadow) = &s.shadow else { return self.shadow.SetBrush(None::<&CompositionBrush>) };
        self.shadow.SetBrush(shadow)?;
        let (r, (dx, dy)) = (s.shadow_reach, s.shadow_drop);
        self.shadow.StartAnimation(h!("Offset"), &expr(&HSTRING::from(format!("Vector3(g.px - g.w * g.ax - {}, g.py - g.h * g.ay - {}, 0)", r - dx, r - dy)))?)?;
        self.shadow.StartAnimation(h!("Size"), &expr(&HSTRING::from(format!("Vector2(g.w + {}, g.h + {})", r * 2.0, r * 2.0)))?)
    }

    /// Let the edge away from the resting point, or both sides of a column, rise around the pointer, or stay straight with `None`.
    /// It is more glass on top of this one, which also covers the rim there. Call it after `style`.
    pub fn bulge(&self, p: &Palette, lens: &Lens, b: Option<Bulge>) -> Result<()> {
        let body = self.tint.Parent()?;
        if let Some((old, _)) = self.bulge.take() {
            self.content.Parent()?.Children()?.Remove(&self.content)?;
            body.Children()?.InsertAtTop(&self.content)?;
            self.root.Children()?.Remove(&old)?;
        }
        let Some(Bulge { column, rise, half, first, corner }) = b else { return Ok(()) };
        let c = &self.gfx.compositor;
        let up = self.anchor.get().1 > 0.5;
        let dirs: &[f32] = if column {
            &[-1.0, 1.0]
        } else if up {
            &[-1.0]
        } else {
            &[1.0]
        };
        // Everything is said along the glass and across it.
        let (long, thick) = if column { ("g.h", "g.w") } else { ("g.w", "g.h") };
        let turn = |along: f32, across: f32| if column { Vector2 { X: across, Y: along } } else { Vector2 { X: along, Y: across } };
        let two = |along: &str, across: &str| if column { format!("Vector2({across}, {along})") } else { format!("Vector2({along}, {across})") };
        let three = |along: &str, across: &str| if column { format!("Vector3({across}, {along}, 0)") } else { format!("Vector3({along}, {across}, 0)") };
        // It begins further in than the edge, to cover the rim there, also when that lies between two pixels.
        const IN: f32 = 2.0;
        let tall = rise + IN;

        let props = c.CreatePropertySet()?;
        let expr = |e: &str| -> Result<ExpressionAnimation> {
            let x = self.expr(&HSTRING::from(e))?;
            x.SetReferenceParameter(h!("l"), &lens.props)?;
            x.SetReferenceParameter(h!("b"), &props)?;
            Ok(x)
        };
        let set = |name: &str, e: &str| -> Result<()> {
            props.InsertScalar(&HSTRING::from(name), 0.0)?;
            props.StartAnimation(&HSTRING::from(name), &expr(e)?)
        };
        let (left, top) = ("g.px - g.w * g.ax", "g.py - g.h * g.ay");
        set("from", if column { top } else { left })?;
        set("top", if column { left } else { top })?;
        // Whole pixels, or a seam shows between the two sides.
        set("x", &format!("Round(b.from + Clamp(l.x - l.s, {first}, Max({first}, {long} - {first})))"))?;
        set("high", &format!("{rise} * l.k"))?;

        let overlay = self.rim.Size()?;
        let screen = turn(overlay.X, overlay.Y);
        // What a clip cuts off before and after a point along the glass, and across it.
        let (before, after) = if column { (h!("TopInset"), h!("BottomInset")) } else { (h!("LeftInset"), h!("RightInset")) };
        let (over, under) = if column { (h!("LeftInset"), h!("RightInset")) } else { (h!("TopInset"), h!("BottomInset")) };
        let layer = || -> Result<ContainerVisual> {
            let v = c.CreateContainerVisual()?;
            v.SetSize(overlay)?;
            Ok(v)
        };
        // Glass in the shape of `clip`: the backdrop, and one or more tints, each in its place.
        let glass = |clip: &CompositionGeometricClip, at: &str, size: &str, tints: &[(CompositionBrush, &str, &str)]| -> Result<ContainerVisual> {
            let v = layer()?;
            v.SetClip(clip)?;
            let back = (self.backdrop.Brush()?, at, size);
            for (i, (brush, at, size)) in std::iter::once(&back).chain(tints).enumerate() {
                let part = c.CreateSpriteVisual()?;
                part.SetBrush(brush)?;
                if i == 0 && self.wallpaper.get() {
                    part.SetSize(overlay)?;
                } else {
                    part.StartAnimation(h!("Offset"), &expr(at)?)?;
                    part.StartAnimation(h!("Size"), &expr(size)?)?;
                }
                v.Children()?.InsertAtTop(&part)?;
            }
            Ok(v)
        };
        let outline = |shape: &CompositionSpriteShape, brush: &CompositionBrush| -> Result<ShapeVisual> {
            let v = c.CreateShapeVisual()?;
            v.SetSize(overlay)?;
            shape.SetStrokeThickness(if p.edge.is_some() { 2.0 } else { 1.0 })?;
            shape.SetStrokeBrush(brush)?;
            v.Shapes()?.Append(shape)?;
            Ok(v)
        };
        let (tint, rim) = if up { (p.tint.0, p.rim.0) } else { (p.tint.1, p.rim.1) };
        let (tint, line) = (c.CreateColorBrushWithColor(ui_color(tint))?, c.CreateColorBrushWithColor(ui_color(rim))?);
        if column {
            // The rim gets fainter on the way down.
            let x = expr(&format!("ColorLerp(c0, c1, Clamp((b.x - b.from) / Max({long}, 1), 0, 1))"))?;
            x.SetColorParameter(h!("c0"), ui_color(p.rim.0))?;
            x.SetColorParameter(h!("c1"), ui_color(p.rim.1))?;
            line.StartAnimation(h!("Color"), &x)?;
        }
        let (tint, rim): (CompositionBrush, CompositionBrush) = (tint.cast()?, line.cast()?);

        let root = layer()?;
        for (side, room) in [(-1.0, "b.x - b.from"), (1.0, &format!("b.from + {long} - b.x"))] {
            let n = if side < 0.0 { "l" } else { "r" };
            // The slope has this much room before the round end. Where that is little, the end itself rises.
            set(&format!("room{n}"), &format!("Clamp({room} - {corner}, 1, {half})"))?;
            let (room, end) = (format!("b.room{n}"), format!("b.end{n}"));
            // It hardly gives way at first, or a dent shows between the end and the slope.
            set(&format!("end{n}"), &format!("b.high * (1 - Pow({room} / {half}, 3) * (4 - 3 * {room} / {half}))"))?;

            // The end: this glass once more, but higher, from there to the pointer.
            let y = if column || up { format!("(b.top - {end})") } else { "b.top".into() };
            let plus = format!("({thick} + {} * {end})", dirs.len());
            let geo = c.CreateRoundedRectangleGeometry()?;
            geo.StartAnimation(h!("Offset"), &expr(&two("b.from", &y))?)?;
            geo.StartAnimation(h!("Size"), &expr(&two(long, &plus))?)?;
            geo.StartAnimation(h!("CornerRadius"), &expr("Vector2(Min(g.r, g.h / 2), Min(g.r, g.h / 2))")?)?;
            let line = c.CreateRoundedRectangleGeometry()?;
            line.StartAnimation(h!("Offset"), &expr(&two("b.from + 0.5", &format!("{y} + 0.5")))?)?;
            line.StartAnimation(h!("Size"), &expr(&two(&format!("Max({long} - 1, 0)"), &format!("Max({plus} - 1, 0)")))?)?;
            line.StartAnimation(h!("CornerRadius"), &expr("Vector2(Max(Min(g.r, g.h / 2) - 0.5, 0), Max(Min(g.r, g.h / 2) - 0.5, 0))")?)?;
            let (whole, size) = (three("b.from", &y), two(long, &plus));
            let above = if up { format!("Vector3(b.from, b.top - {rise}, 0)") } else { "Vector3(b.from, b.top + g.h, 0)".into() };
            let strip = format!("Vector2(g.w, {rise})");
            let tints = if column {
                vec![(self.tint.Brush()?, whole.as_str(), size.as_str())]
            } else {
                vec![(self.tint.Brush()?, "Vector3(b.from, b.top, 0)", "Vector2(g.w, g.h)"), (tint.clone(), above.as_str(), strip.as_str())]
            };
            let raised = layer()?;
            let cut = c.CreateInsetClip()?;
            if side < 0.0 {
                cut.StartAnimation(after, &expr(&format!("{} - b.x", screen.X))?)?;
            } else {
                cut.StartAnimation(before, &expr("b.x")?)?;
            }
            // Nothing to draw while it is not higher.
            cut.StartAnimation(under, &expr(&format!("{end} > 0 ? 0 : {}", screen.Y))?)?;
            raised.SetClip(&cut)?;
            raised.Children()?.InsertAtTop(&glass(&c.CreateGeometricClipWithGeometry(&geo)?, &whole, &size, &tints)?)?;
            let shape = c.CreateSpriteShapeWithGeometry(&line)?;
            let brush = self.rim.Shapes()?.GetAt(0)?.cast::<CompositionSpriteShape>()?.StrokeBrush()?;
            raised.Children()?.InsertAtTop(&outline(&shape, &brush)?)?;
            root.Children()?.InsertAtTop(&raised)?;

            // The slope on it.
            for &dir in dirs {
                let up = dir < 0.0;
                let foot = if up { format!("(b.top - {end} + {IN})") } else { format!("(b.top + {thick} + {end} - {IN})") };
                // As large as it gets: a path that is scaled up would show its corners.
                let at = |x: f32, y: f32| turn(x * half * side, y * tall * dir);
                let curve = D2D1_BEZIER_SEGMENT { point1: at(0.6, 1.0), point2: at(0.4, 0.0), point3: at(1.0, 0.0) };
                let area = path(&self.gfx, |s| unsafe {
                    s.BeginFigure(at(0.0, 0.0), D2D1_FIGURE_BEGIN_FILLED);
                    s.AddLine(at(0.0, 1.0));
                    s.AddBezier(&curve);
                    s.EndFigure(D2D1_FIGURE_END_CLOSED);
                })?;
                let line = path(&self.gfx, |s| unsafe {
                    s.BeginFigure(at(0.0, 1.0), D2D1_FIGURE_BEGIN_HOLLOW);
                    s.AddBezier(&curve);
                    s.EndFigure(D2D1_FIGURE_END_OPEN);
                })?;
                let size = expr(&two(&format!("{room} / {half}"), &format!("(b.high - {end} + Min(b.high, {IN})) / {tall}")))?;
                let clip = c.CreateGeometricClipWithGeometry(&area)?;
                clip.StartAnimation(h!("Offset"), &expr(&two("b.x", &foot))?)?;
                clip.StartAnimation(h!("Scale"), &size)?;
                let edge = format!("{foot} - {}", if up { tall } else { 0.0 });
                let place = three(&format!("b.x - {}", if side < 0.0 { half } else { 0.0 }), &edge);
                let whole = two(&half.to_string(), &tall.to_string());
                // From top to bottom of a column its own colours go on.
                let (all, high) = (three("b.from", &edge), two(long, &tall.to_string()));
                let colour = if column { (self.tint.Brush()?, all.as_str(), high.as_str()) } else { (tint.clone(), place.as_str(), whole.as_str()) };
                let slope = layer()?;
                let cut = c.CreateInsetClip()?;
                if up {
                    cut.StartAnimation(under, &expr(&format!("{} - {foot}", screen.Y))?)?;
                } else {
                    cut.StartAnimation(over, &expr(&foot)?)?;
                }
                slope.SetClip(&cut)?;
                slope.Children()?.InsertAtTop(&glass(&clip, &place, &whole, &[colour])?)?;
                let shape = c.CreateSpriteShapeWithGeometry(&line)?;
                shape.SetIsStrokeNonScaling(true)?;
                shape.StartAnimation(h!("Offset"), &expr(&two("b.x", &format!("{foot} - {}", dir * 0.5)))?)?;
                shape.StartAnimation(h!("Scale"), &size)?;
                slope.Children()?.InsertAtTop(&outline(&shape, &rim)?)?;
                root.Children()?.InsertAtTop(&slope)?;
            }
        }
        // What is on the glass stays on top of it.
        let front = layer()?;
        front.SetClip(&body.Clip()?)?;
        body.Children()?.Remove(&self.content)?;
        front.Children()?.InsertAtTop(&self.content)?;
        root.Children()?.InsertAtTop(&front)?;
        self.root.Children()?.InsertAbove(&root, &self.rim)?;
        self.bulge.replace(Some((root, props)));
        Ok(())
    }

    pub fn resize_overlay(&self, w: f32, h: f32) -> Result<()> {
        let s = Vector2 { X: w, Y: h };
        self.rim.SetSize(s)?;
        self.tint.Parent()?.cast::<Visual>()?.SetSize(s)
    }

    /// Tie content of size `w`×`h` to the resting point: while the glass grows from its bottom
    /// edge the content stays on that edge and is only uncovered.
    pub fn pin(&self, v: &ContainerVisual, w: f32, h: f32) -> Result<()> {
        v.SetSize(Vector2 { X: w, Y: h })?;
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(g.px - {w} * g.ax, g.py - {h} * g.ay, 0)")))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("Offset"), &x)
    }

    fn numbers(&self, s: Shape) -> [f32; 5] {
        let (ax, ay) = self.anchor.get();
        [s.rect.x + s.rect.w * ax, s.rect.y + s.rect.h * ay, s.rect.w, s.rect.h, s.radius]
    }

    /// Change the resting point without moving anything.
    pub fn set_anchor(&self, ax: f32, ay: f32) -> Result<()> {
        if self.anchor.get() == (ax, ay) {
            return Ok(());
        }
        let now = Instant::now();
        let shape = self.shape(now);
        self.anchor.set((ax, ay));
        self.props.InsertScalar(h!("ax"), ax)?;
        self.props.InsertScalar(h!("ay"), ay)?;
        self.move_to(shape, None)
    }

    /// Head for a shape. `None` jumps there.
    pub fn move_to(&self, s: Shape, spring: Option<Spring>) -> Result<()> {
        let now = Instant::now();
        let target = self.numbers(s);
        let mut vals = self.values.borrow_mut();
        for (i, a) in vals.iter_mut().enumerate() {
            if a.target() == target[i] && (spring.is_some() || a.settled(now)) {
                continue;
            }
            drive(&self.gfx.compositor, &self.props, NAMES[i], a, target[i], spring, now)?;
        }
        Ok(())
    }
    /// Put what has arrived where it belongs once more. A spring that runs while the screen is off can get
    /// stuck on its way, and nothing tells.
    pub fn settle(&self) -> Result<()> {
        let now = Instant::now();
        for (a, name) in self.values.borrow_mut().iter_mut().zip(NAMES) {
            if a.settled(now) {
                let to = a.target();
                drive(&self.gfx.compositor, &self.props, name, a, to, None, now)?;
            }
        }
        Ok(())
    }
    /// Where it is on screen right now.
    pub fn shape(&self, now: Instant) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].value(now));
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    pub fn target(&self) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].target());
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    /// How long until nothing of it is more than a pixel from where it belongs.
    pub fn left(&self, now: Instant) -> Duration {
        self.values.borrow().iter().map(|v| v.left(now, 1.0)).max().unwrap_or_default()
    }
    pub fn settled(&self, now: Instant) -> bool {
        self.values.borrow().iter().all(|v| v.settled(now))
    }
    pub fn visible(&self) -> bool {
        self.visible.get()
    }
    pub fn show(&self) -> Result<()> {
        self.visible.set(true);
        self.fade_until.set(None);
        self.root.SetIsVisible(true)?;
        fade(&self.root, None, 1.0, Duration::ZERO, Duration::ZERO)?;
        scale(&self.root, None, 1.0, None, Duration::ZERO)
    }
    pub fn hide(&self) -> Result<()> {
        self.visible.set(false);
        self.fade_until.set(None);
        self.root.SetIsVisible(false)
    }
    /// Have all of it drawn again for a moment. Windows keeps the blur it has until something in front of
    /// it changes, even one that was made while other glass was open.
    pub fn freshen(&self) -> Result<()> {
        fade(&self.veil, Some(1.0), 0.0, Duration::from_millis(1500), Duration::ZERO)
    }
    /// Only what is in it can be seen, because it lies on glass that is there for several.
    pub fn bare(&self, on: bool, time: Duration) -> Result<()> {
        if self.bare.replace(on) == on {
            return Ok(());
        }
        let parts: [Visual; 4] = [self.shadow.cast()?, self.backdrop.cast()?, self.tint.cast()?, self.rim.cast()?];
        parts.iter().try_for_each(|v| fade(v, None, if on { 0.0 } else { 1.0 }, time, Duration::ZERO))
    }
    /// It ends where windows begin, so it throws no shadow on them.
    pub fn flat(&self) -> Result<()> {
        self.shadow.SetIsVisible(false)
    }
    /// Give way a little under the finger.
    pub fn press(&self, down: bool, on: Option<Spring>) -> Result<()> {
        if self.pressed.replace(down) == down {
            return Ok(());
        }
        let r = self.target().rect;
        self.root.SetCenterPoint(Vector3 { X: r.cx(), Y: r.cy(), Z: 0.0 })?;
        scale(&self.root, None, if down { 0.955 } else { 1.0 }, on, Duration::ZERO)
    }
    /// Rise towards the pointer by so many pixels; none to lie down again.
    pub fn lift(&self, by: (f32, f32), on: Option<Spring>) -> Result<()> {
        let was = self.lifted.replace(by);
        if was.0 != by.0 {
            go(&self.root, h!("Offset.X"), None, by.0, on, Duration::ZERO)?;
        }
        if was.1 != by.1 {
            go(&self.root, h!("Offset.Y"), None, by.1, on, Duration::ZERO)?;
        }
        Ok(())
    }
    /// The point that stays while the glass grows, for expressions about it.
    pub(crate) fn rest(&self, v: &Visual) -> Result<()> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(h!("Vector3(g.px, g.py, 0)"))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("CenterPoint"), &x)
    }
    pub fn anchor(&self) -> (f32, f32) {
        self.anchor.get()
    }
    /// Fade and scale in from the point nearest its owner.
    pub fn pop_in(&self, from: (f32, f32), time: Duration) -> Result<()> {
        self.show()?;
        if time.is_zero() {
            return Ok(());
        }
        self.root.SetCenterPoint(Vector3 { X: from.0, Y: from.1, Z: 0.0 })?;
        fade(&self.root, Some(0.0), 1.0, time, Duration::ZERO)?;
        zoom(&self.root, Some(0.93), 1.0, time)
    }
    pub fn pop_out(&self, time: Duration) -> Result<()> {
        if time.is_zero() || !self.visible() {
            return self.hide();
        }
        self.fade_out(time)?;
        zoom(&self.root, None, 0.96, time)
    }
    /// Appear in place. On its way out it turns around where it is.
    pub fn fade_in(&self, time: Duration) -> Result<()> {
        let from = (!self.leaving()).then_some(0.0);
        self.visible.set(true);
        self.fade_until.set(None);
        self.root.SetIsVisible(true)?;
        fade(&self.root, from, 1.0, time, Duration::ZERO)
    }
    pub fn fade_out(&self, time: Duration) -> Result<()> {
        self.visible.set(false);
        self.fade_until.set(Some(Instant::now() + time));
        fade(&self.root, None, 0.0, time, Duration::ZERO)
    }
    /// Slide out of `from` to where it belongs. What is in it moves with the anchor.
    pub fn slide_in(&self, from: Shape, on: Option<Spring>, time: Duration) -> Result<()> {
        let to = self.target();
        self.show()?;
        self.move_to(from, None)?;
        self.move_to(to, on)?;
        fade(&self.root, Some(0.0), 1.0, time, Duration::ZERO)
    }
    /// Slide back to `to`, and fade only when little is left to be seen.
    pub fn slide_out(&self, to: Shape, on: Option<Spring>, time: Duration) -> Result<()> {
        if time.is_zero() || !self.visible() {
            return self.hide();
        }
        self.visible.set(false);
        self.fade_until.set(Some(Instant::now() + time));
        self.move_to(to, on)?;
        fade(&self.root, None, 0.0, time / 4, time * 3 / 4)
    }
    /// On its way out, but still to be seen.
    pub fn leaving(&self) -> bool {
        self.fade_until.get().is_some()
    }
    /// Finish a `pop_out`. Returns when to call again.
    pub fn tick(&self, now: Instant) -> Result<Option<Instant>> {
        match self.fade_until.get() {
            Some(t) if now >= t => self.hide().map(|_| None),
            other => Ok(other),
        }
    }
}

/// Run one number on a spring in the compositor, starting from where it is and how fast it moves.
pub fn drive(c: &Compositor, props: &CompositionPropertySet, name: &HSTRING, a: &mut Animated, target: f32, spring: Option<Spring>, now: Instant) -> Result<()> {
    let from = a.value(now);
    let v = a.go(now, target, spring);
    match spring {
        Some(s) if !a.settled(now) => {
            let x = c.CreateSpringScalarAnimation()?;
            x.SetDampingRatio(s.zeta)?;
            x.SetPeriod(span(s.period()))?;
            x.SetInitialValue(&single(from)?)?;
            x.SetInitialVelocity(v)?;
            x.SetFinalValue(&single(target)?)?;
            swing(&props.cast()?, name, &x, s, target, Duration::ZERO)
        }
        _ => {
            props.InsertScalar(name, target)?;
            put(props, name, target)
        }
    }
}

pub fn fade(v: &impl Interface, from: Option<f32>, to: f32, time: Duration, delay: Duration) -> Result<()> {
    fade_by(ease, v, from, to, time, delay)
}
/// Stays in sight for most of the time, for what should be seen leaving.
pub fn fade_late(v: &impl Interface, to: f32, time: Duration, delay: Duration) -> Result<()> {
    fade_by(|c| c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.85, Y: 1.0 }), v, None, to, time, delay)
}
fn fade_by(ease: impl Fn(&Compositor) -> Result<CubicBezierEasingFunction>, v: &impl Interface, from: Option<f32>, to: f32, time: Duration, delay: Duration) -> Result<()> {
    let v: Visual = v.cast()?;
    if time.is_zero() {
        v.SetOpacity(to)?;
        return put(&v, h!("Opacity"), to);
    }
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease(&c)?)?;
    a.SetDuration(span(time))?;
    if !delay.is_zero() {
        a.SetDelayTime(span(delay))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    v.StartAnimation(h!("Opacity"), &a)
}

/// Both sides of a visual's size, each animated on its own: other movements touch only one of them.
const SIDES: [&HSTRING; 2] = [h!("Scale.X"), h!("Scale.Y")];

pub fn zoom(v: &impl Interface, from: Option<f32>, to: f32, time: Duration) -> Result<()> {
    let v: Visual = v.cast()?;
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease(&c)?)?;
    a.SetDuration(span(time.max(Duration::from_millis(1))))?;
    SIDES.iter().try_for_each(|n| run(&v.cast()?, n, &a))
}

/// Set one number of something that may be moving, at once. An animation surely takes the place of
/// the one before. A value set after stopping that one can get lost, because the compositor skips
/// what it believes to be there already and does not know where the animation has got to.
pub fn put(o: &impl Interface, name: &HSTRING, v: f32) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let a = o.Compositor()?.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrame(0.0, v)?;
    a.InsertKeyFrame(1.0, v)?;
    a.SetDuration(span(Duration::from_millis(1)))?;
    run(&o, name, &a)
}

/// Send one number of something to a value: on a spring that starts from where it is, as fast as it
/// moves, or from `from`; without a spring at once. It sets out `after` a while.
pub fn go(o: &impl Interface, name: &HSTRING, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    go_at(o, name, from, to, on, after, None)
}
/// The same with a speed of its own to set out with.
pub fn go_at(o: &impl Interface, name: &HSTRING, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration, speed: Option<f32>) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let c = o.Compositor()?;
    // A spring without a way to go would not even start, and leave everything as it is.
    let Some(s) = on.filter(|_| from != Some(to)) else {
        return put(&o, name, to);
    };
    let a = c.CreateSpringScalarAnimation()?;
    a.SetDampingRatio(s.zeta)?;
    a.SetPeriod(span(s.period()))?;
    a.SetFinalValue(&single(to)?)?;
    if let Some(f) = from {
        a.SetInitialValue(&single(f)?)?;
    }
    if let Some(v) = speed {
        a.SetInitialVelocity(v)?;
    }
    if !after.is_zero() {
        a.SetDelayTime(span(after))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    swing(&o, name, &a, s, to, after)
}
pub fn scale(v: &impl Interface, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    SIDES.iter().try_for_each(|n| go(v, n, from, to, on, after))
}

/// Quick start, long soft landing.
pub fn ease(c: &Compositor) -> Result<CubicBezierEasingFunction> {
    c.CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.3, Y: 1.0 })
}
