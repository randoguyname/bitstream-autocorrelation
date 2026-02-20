
pub type SampleType = f32;
pub type BitstreamType = usize;
pub const BITS_PER_STREAM_ITEM: usize = core::mem::size_of::<BitstreamType>() * 8;

pub const WINDOW_SIZE: usize = 2048;
pub const VALUES_PER_WINDOW: usize = WINDOW_SIZE / BITS_PER_STREAM_ITEM;
