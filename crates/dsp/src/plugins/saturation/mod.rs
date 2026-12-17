mod purest_drive;

pub(crate) use purest_drive::PurestDrivePlugin;

mod tube2;
pub(crate) use tube2::Tube2Plugin;

#[cfg(test)]
fn assert_reference(kind: u16, params: &[f32], rate: f32, input: &[u8], reference: &[u8]) {
    assert_eq!(input.len(), reference.len());
    let mut rack = crate::plugins::PluginRack::new(rate);
    rack.add(1, crate::plugins::create_plugin(kind, params).unwrap())
        .unwrap();
    let mut residual = 0.0;
    crate::alloc_probe::arm();
    for (frame, expected) in input
        .as_chunks::<16>()
        .0
        .iter()
        .zip(reference.as_chunks::<16>().0)
    {
        let left = f64::from_le_bytes(frame[..8].try_into().unwrap()) as f32;
        let right = f64::from_le_bytes(frame[8..].try_into().unwrap()) as f32;
        let output = rack.process_frame(left, right);
        for (value, bytes) in [output.0, output.1]
            .into_iter()
            .zip(expected.as_chunks::<8>().0)
        {
            let error = f64::from(value) - f64::from_le_bytes(*bytes);
            residual += error * error;
        }
    }
    let allocations = crate::alloc_probe::disarm();
    assert_eq!(allocations, 0);
    let rms = (residual / (input.len() / 8) as f64).sqrt();
    assert!(rms < 1e-5, "reference residual exceeds -100 dBFS: {rms}");
}

mod density2;
mod spiral2;
pub(crate) use density2::Density2Plugin;
pub(crate) use spiral2::Spiral2Plugin;

mod totape6;
pub(crate) use totape6::ToTape6Plugin;
