use tracing::{debug};

use crate::constants::*;
use crate::median::FrequencyMedianFilter;
use crate::period_detector::{PeriodDetector};

pub struct PitchDetector {
    period_detector: PeriodDetector,
    frequency: SampleType,
    frames_since_last_shift: usize,
    sample_rate: usize,
    median: FrequencyMedianFilter,
}


impl PitchDetector {
    const MIN_PERIODICITY_FOR_SHIFT: SampleType = 0.8;
    const MIN_PERIODICITY_FOR_CONFIDENT_SHIFT: SampleType = 0.9;

    pub fn new(sample_rate: usize) -> Self {
        PitchDetector { period_detector: PeriodDetector::default(), frequency: -1.0, frames_since_last_shift: 0, sample_rate, median: FrequencyMedianFilter::default() }
    }

    fn period_to_pitch(&self, period: SampleType) -> SampleType {
        debug!("Period {} at {}hZ = {}hZ", period, self.sample_rate, self.sample_rate as SampleType / period);
        self.sample_rate as SampleType / period
    }

    pub fn detect(&mut self, window: [SampleType; WINDOW_SIZE], shift: &mut bool) -> SampleType {
        let (incoming_period, periodicity) = self.period_detector.detect(window);

        if periodicity < PitchDetector::MIN_PERIODICITY_FOR_SHIFT {
            self.frames_since_last_shift = 0;
        }
        
        if incoming_period <= 0.0 {
            return -1.0;
        }

        let incoming_frequency = self.period_to_pitch(incoming_period);

        if incoming_frequency == 0.0 {
            return -1.0
        }

        if self.frequency == -1.0 && periodicity > PitchDetector::MIN_PERIODICITY_FOR_SHIFT {
            return incoming_frequency;
        }

        let error = self.frequency / 32 as SampleType;

        if (self.frequency - incoming_frequency).abs() < error {
            return incoming_frequency;
        }

        if self.frames_since_last_shift >= 5 {
            debug!("Checking for harmonics & subharmonics");
            // check for subharmonics
            if incoming_frequency < self.frequency {
                let harmonic_index_estimate = (self.frequency / incoming_frequency).round();
                let subharmonic_frequency = incoming_frequency * harmonic_index_estimate;
                if (subharmonic_frequency - self.frequency).abs() < error {
                    return subharmonic_frequency;
                }
            }

            // check for harmonics
            if incoming_frequency > self.frequency {
                let harmonic_index_estimate = (incoming_frequency / self.frequency).round();
                let harmonic_frequency = incoming_frequency / harmonic_index_estimate;
                if (harmonic_frequency - self.frequency).abs() < error {
                    return harmonic_frequency;
                }
            }

            debug!("No harmonics found");
        } else {
            debug!("Not long enough since shift to check for harmonics ({})", self.frames_since_last_shift);
        }

        // pitch shift management:

        if periodicity < PitchDetector::MIN_PERIODICITY_FOR_SHIFT { // if not periodic enough, reject
            return -1.0;
        }

        if periodicity > PitchDetector::MIN_PERIODICITY_FOR_CONFIDENT_SHIFT {
            debug!("Confident shift at {}", periodicity);
            *shift = true;
            return incoming_frequency;
        }

        

        debug!("Unconfident shift at {}", periodicity);

        // *shift = true;
        // incoming_frequency // TODO: add extra check
        -1.0

    }

    pub fn process(&mut self, window: [SampleType; WINDOW_SIZE]) -> Result<SampleType, Option<SampleType>> {
        if window[0] == 0.0
            && window.iter().max_by(|x,y| f32::total_cmp(x, y)) == window.iter().min_by(|x,y| f32::total_cmp(x, y)) {
                return Err(if self.frequency != -1.0 {Some(self.frequency)} else {None});
            }

        let mut shift = false;
        let frequency = self.detect(window, &mut shift);

        if frequency == -1.0 {
            return Err(if self.frequency != -1.0 {
                Some(self.frequency)
            } else {
                None
            });
        }

        let f = self.median.process(frequency);

        if shift && f == frequency { // if shift, and still shift after median filter
            debug!("Shift detected, reset frames from {}", self.frames_since_last_shift);
            self.frames_since_last_shift = 0;
        } else {
            debug!("Shift not detected, increment frames from {}", self.frames_since_last_shift);
            self.frames_since_last_shift += 1;
        }

        

        self.frequency = f;
        Ok(f)
    }


}
