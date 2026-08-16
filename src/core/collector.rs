use crate::core::model::{DeviceInfo, Sample};

/// Abstraction over OS-specific hardware access. The only trait the product
/// needs: one static inventory + periodic live samples.
pub trait Collector: Send {
    /// Static hardware inventory. Computed once; the returned reference is
    /// stable across `refresh` calls.
    fn summary(&mut self) -> &DeviceInfo;
    /// A fresh snapshot of every live sensor.
    fn refresh(&mut self) -> Sample;
}
