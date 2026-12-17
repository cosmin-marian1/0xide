//! Dynamics plugins (P02..P07).

mod buttercomp2;
mod multiband_comp;
mod pressure5;
mod varimu;

pub use buttercomp2::ButterComp2Plugin;
pub use multiband_comp::MultibandCompPlugin;
pub use pressure5::Pressure5Plugin;
pub use varimu::VariMuPlugin;

mod debess;
pub(crate) use debess::DeBessPlugin;

mod compresaturator;
pub(crate) use compresaturator::CompresaturatorPlugin;
