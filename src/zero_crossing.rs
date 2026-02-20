use crate::constants::*;

#[derive(Default, Clone, Copy)]
pub struct ZeroCrossing {
    pub start: usize,
    pub end: usize,
    pub peak_amplitude: SampleType,
    pub sign: bool,
    crossing_pair: [SampleType; 2],
}

impl ZeroCrossing {
    pub const HYSTERESIS: SampleType = 0.0015; // TODO: add this back in

    pub fn new(start: usize, crossing_pair: [SampleType; 2]) -> Self {
        ZeroCrossing {
            start,
            end: start,
            peak_amplitude: crossing_pair[1].abs(),
            crossing_pair,
            sign: crossing_pair[1] > 0.0,
        }
    }

    pub fn period(&self, other: &Self) -> usize {
        other.start.saturating_sub(self.start)
    }

    pub fn fractional_period(&self, other: &Self) -> SampleType {
        self.period(other) as SampleType + self.fractional_increment() - other.fractional_increment()
    }

    fn fractional_increment(&self) -> SampleType {
        self.crossing_pair[1] / (self.crossing_pair[1] - self.crossing_pair[0])
    }
}

