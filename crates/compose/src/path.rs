//! A Direct2D path as a shape of the compositor.
use crate::gfx::Gfx;
use windows::core::*;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::{IGeometrySource2DInterop, IGeometrySource2DInterop_Impl};
use windows::UI::Composition::{CompositionPath, CompositionPathGeometry};

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source(ID2D1Geometry);

impl IGeometrySource2D_Impl for Source_Impl {}
impl IGeometrySource2DInterop_Impl for Source_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

pub fn path(gfx: &Gfx, draw: impl FnOnce(&ID2D1GeometrySink)) -> Result<CompositionPathGeometry> {
    let g = unsafe {
        let g = gfx.factory.CreatePathGeometry()?;
        let s = g.Open()?;
        draw(&s);
        s.Close()?;
        g
    };
    let source: IGeometrySource2D = Source(g.cast()?).into();
    gfx.compositor.CreatePathGeometryWithPath(&CompositionPath::Create(&source)?)
}
