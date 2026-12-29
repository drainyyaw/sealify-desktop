use windows::{
    Foundation::{IPropertyValue, PropertyValue},
    Graphics::Effects::{
        IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
    },
    UI::Composition::{CompositionEffectBrush, CompositionEffectSourceParameter, Compositor},
    Win32::{
        Foundation::{E_INVALIDARG, E_NOTIMPL, E_POINTER},
        Graphics::Direct2D::CLSID_D2D1GaussianBlur,
        System::WinRT::Graphics::Direct2D::{
            GRAPHICS_EFFECT_PROPERTY_MAPPING, GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT,
            IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl,
        },
    },
};
use windows_collections::IIterable;
use windows_core::{GUID, HSTRING, Interface, PCWSTR, Result, implement};

const DEVIATION: &str = "Frost.StandardDeviation";

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Gaussian(CompositionEffectSourceParameter);

impl IGraphicsEffectSource_Impl for Gaussian_Impl {}
impl IGraphicsEffect_Impl for Gaussian_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::from("Frost"))
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
impl IGraphicsEffectD2D1Interop_Impl for Gaussian_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(CLSID_D2D1GaussianBlur)
    }
    fn GetNamedPropertyMapping(
        &self,
        name: &PCWSTR,
        index: *mut u32,
        mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> Result<()> {
        if name.is_null() || index.is_null() || mapping.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: Composition supplies a terminated name and writable outputs
        // for the duration of this private effect's interface call.
        unsafe {
            if !name
                .as_wide()
                .iter()
                .copied()
                .eq("StandardDeviation".encode_utf16())
            {
                return Err(E_INVALIDARG.into());
            }
            *index = 0;
            *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
        }
        Ok(())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(3)
    }
    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingle(0.0)?, // StandardDeviation
            1 => PropertyValue::CreateUInt32(1)?,   // Balanced optimization
            2 => PropertyValue::CreateUInt32(1)?,
            _ => return Err(E_INVALIDARG.into()),
        }
        .cast()
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        if index != 0 {
            return Err(E_INVALIDARG.into());
        }
        self.0.cast()
    }
}

pub fn brush(compositor: &Compositor) -> Result<CompositionEffectBrush> {
    let name = HSTRING::from("Desktop");
    let effect: IGraphicsEffect = Gaussian(CompositionEffectSourceParameter::Create(&name)?).into();
    let properties: IIterable<HSTRING> = vec![HSTRING::from(DEVIATION)].into();
    let factory = compositor.CreateEffectFactoryWithProperties(&effect, &properties)?;
    let brush = factory.CreateBrush()?;
    brush.SetSourceParameter(&name, &compositor.CreateHostBackdropBrush()?)?;
    Ok(brush)
}

pub fn set(brush: &CompositionEffectBrush, pixels: f32) -> Result<()> {
    brush
        .Properties()?
        .InsertScalar(&HSTRING::from(DEVIATION), pixels)
}
