use crate::bitstream::Bitstream;
use crate::constants::*;
use crate::zero_crossing::ZeroCrossing;
use tracing::debug;

pub struct PeriodDetectorCollector {
    period: usize,
    fractional_period: SampleType,
    periodicity: SampleType,
    harmonic_index: i8,
}

impl Default for PeriodDetectorCollector {
    fn default() -> Self {
        PeriodDetectorCollector {
            period: 0,
            fractional_period: 0.0,
            periodicity: 0.0,
            harmonic_index: 0,
        }   
    }
}

impl PeriodDetectorCollector {
    const PERIODICITY_DIFF_FACTOR: SampleType = 0.008;
    const PERIOD_DIFF_THRESHOLD: SampleType = (WINDOW_SIZE / 2) as SampleType * PeriodDetectorCollector::PERIODICITY_DIFF_FACTOR;
    
    const HARMONIC_PERIODICY_FACTOR: usize = 24;
    const HARMONIC_PERIODICITY_THRESHOLD: SampleType = PeriodDetectorCollector::HARMONIC_PERIODICY_FACTOR as SampleType * 2.0 / WINDOW_SIZE as SampleType;

    pub fn collect(&mut self, period: usize, periodicity: SampleType, first_zc: &ZeroCrossing, second_zc: &ZeroCrossing) {
        if self.period == 0 {
            self.period = period;
            self.periodicity = periodicity;
            self.fractional_period = first_zc.fractional_period(second_zc);
            self.harmonic_index = 1;

            return;
        }

        if period > self.period { // check for subharmonics
            let harmonic_index_estimate = (period as SampleType / self.period as SampleType).round() as i8;
            let harmonic_period = period as SampleType / harmonic_index_estimate as SampleType;

            if (harmonic_period - self.period as SampleType).abs() > PeriodDetectorCollector::PERIOD_DIFF_THRESHOLD {
                // too different to be harmonics

                if periodicity > self.periodicity {
                    // choose this over current as fundamental

                    self.period = period;
                    self.periodicity = periodicity;
                    self.fractional_period = first_zc.fractional_period(second_zc);
                    self.harmonic_index = 1;

                }

                return;
                
            }

            if periodicity < self.periodicity || harmonic_index_estimate == self.harmonic_index {
                return;
            }

            if (periodicity - self.periodicity).abs() < PeriodDetectorCollector::HARMONIC_PERIODICITY_THRESHOLD {
                // this is a stronger subharmonic – use to recalc fundamental later more accurately
                debug!("{} is a subharmonic of {} ({} vs {})", period, self.period, periodicity, self.periodicity);
                self.fractional_period = first_zc.fractional_period(second_zc);
                self.periodicity = periodicity;
                self.harmonic_index = harmonic_index_estimate;
            } else {
                debug!("Replacing {} with {} ({} vs {})", self.period, period, self.periodicity, periodicity);
                // this is a stronger, different frequency – save as fundamental
                self.period = period;
                self.periodicity = periodicity;
                self.fractional_period = first_zc.fractional_period(second_zc);
                self.harmonic_index = 1;
            }

            return;
        }

        if periodicity > self.periodicity {
            // choose this over current as fundamental

            self.period = period;
            self.periodicity = periodicity;
            self.fractional_period = first_zc.fractional_period(second_zc);
            self.harmonic_index = 1;

        }
    }
}

pub struct PeriodDetector {
    bitstream: Bitstream,
    zero_crossings: [ZeroCrossing; WINDOW_SIZE],
    zero_crossing_index: usize,
    completed_period: [bool; WINDOW_SIZE / 2],
}

impl Default for PeriodDetector {
    fn default() -> Self {
        PeriodDetector { bitstream: Bitstream::default(), zero_crossings: [ZeroCrossing::default(); WINDOW_SIZE], completed_period: [false; WINDOW_SIZE / 2], zero_crossing_index: 0 }
    }
}

impl PeriodDetector {
    const PULSE_THRESHOLD: SampleType = 0.6;
    const MIN_PERIOD: usize = 32;

    fn get_count(&self, pos: usize) -> usize {
        let (index, shift) = self.bitstream.get_pos(pos);

        let shift2 = BITS_PER_STREAM_ITEM - shift;

        let mut count: usize = 0;

        for offset in 0..(VALUES_PER_WINDOW / 2) { // half the array
            let mut bacf_bits = self.bitstream.bits[offset + index].unbounded_shr(shift as u32);
            bacf_bits |= self.bitstream.bits[offset + index + 1].unbounded_shl(shift2 as u32);

            count += (self.bitstream.bits[offset] ^ bacf_bits).count_ones() as usize;
        }
        
        count
    }

    // Similar to get_count, but also checks for low resolution
    fn autocorrelate(&self, initial_pos: usize) -> (usize, usize) {
        let mut count = self.get_count(initial_pos);
        let mut pos = initial_pos;

        if initial_pos < 32 { // search for better values at low resolution
            // search upwards for better values

            for new_pos in (initial_pos + 1)..(WINDOW_SIZE / 2) {
                let new_count = self.get_count(new_pos);
                if new_count > count {
                    break;
                }
                count = new_count;
                pos = new_pos;
            }
            
            // search downwards for better values
            for new_pos in ((initial_pos - 1)..(PeriodDetector::MIN_PERIOD)).rev() {
                let new_count = self.get_count(new_pos);
                if new_count > count {
                    break;
                }
                count = new_count;
                pos = new_pos;
            }
        }

        (pos, count)
    }

    pub fn detect(&mut self, window: [SampleType; WINDOW_SIZE]) -> (SampleType, SampleType) {
        
        self.bitstream.clear();

        let mut current_crossing = ZeroCrossing::new(0, [0.0, window[0]]);
        
        self.zero_crossing_index = 0;

        // Step 1: calculate and collect zero crossings

        let mut max_pulse: SampleType = 0.0;

        let mut sample_index: usize = 0;
        while sample_index < WINDOW_SIZE {
            if let Some(sample) = window.get(sample_index) {
                let mut done = false;

                if (!current_crossing.sign && *sample > 0.0) || (current_crossing.sign && *sample < 0.0) {
                    // perform hysteresis check by looking forward — a value further than HYSTERESIS confirms the
                    // original cross point, a 0-crossing disproves it.

                    let original_index = sample_index;

                    'hysteresis_subloop: while sample_index < WINDOW_SIZE {
                        if (current_crossing.sign && window[sample_index] < -ZeroCrossing::HYSTERESIS)
                            || (!current_crossing.sign && window[sample_index] > ZeroCrossing::HYSTERESIS) 
                        {
                            current_crossing.end = original_index;
                            sample_index = original_index;
                            done = true;
                            
                            break 'hysteresis_subloop;
                        }

                        if (!current_crossing.sign && window[sample_index] > 0.0)
                            || (current_crossing.sign && window[sample_index] < 0.0) 
                        {
                            sample_index += 1;
                            break 'hysteresis_subloop;
                        }

                        sample_index += 1;
                    }
                }

                if done || sample_index >= WINDOW_SIZE - 1 {
                    // populate bitstream
                    self.bitstream.set_range((current_crossing.start)..(current_crossing.end), current_crossing.sign);
                    
                    max_pulse = max_pulse.max(current_crossing.peak_amplitude);

                    // manage crossings
                    self.zero_crossings[self.zero_crossing_index] = current_crossing;
                    self.zero_crossing_index += 1;

                    if sample_index < WINDOW_SIZE - 1 {
                        current_crossing = ZeroCrossing::new(sample_index, [window[sample_index - 1], *sample]);
                    } 
                } else {
                    // sample does continue
                    current_crossing.peak_amplitude = current_crossing.peak_amplitude.max(sample.abs());
                }

            } else {
                break
            }

            sample_index += 1;
        }

        // Step 2: 

        if self.zero_crossing_index <= 2 {
            return (-1.0, 0.0);
        }

        let pulse_threshold = max_pulse * PeriodDetector::PULSE_THRESHOLD;

        let mut collector = PeriodDetectorCollector::default();
        let mut first: bool = true;

        self.completed_period.fill(false); // reset cache

        'first_zc_loop: for first_zc_index in 0..(self.zero_crossings.len() - 1) {
            let first_zc = match self.zero_crossings.get(first_zc_index) {
                Some(v) => v,
                None => continue 'first_zc_loop,
            };

            if first_zc.peak_amplitude < pulse_threshold {
                continue;
            }

            'second_zc_loop: for second_zc_index in (first_zc_index + 1)..(self.zero_crossings.len()) {
                let second_zc = match self.zero_crossings.get(second_zc_index) {
                    Some (v) => v,
                    None => continue 'second_zc_loop,
                };

                if second_zc.peak_amplitude < pulse_threshold {
                    continue 'second_zc_loop;
                }

                let period = first_zc.period(second_zc);

                if let Some(v) = self.completed_period.get(period) && *v {
                    continue; // skip already completed periods
                }

                if period >= WINDOW_SIZE / 2 {
                    break 'second_zc_loop;
                }

                if period < PeriodDetector::MIN_PERIOD {
                    continue 'second_zc_loop;
                }

                let (detected_period, count) = self.autocorrelate(period);

                if first 
                    && count == 0 {
                    debug!("False correlation check...");
                    let (_, count2) = self.autocorrelate(period / 2);
                    if count2 == 0 {
                        // false correlation, abort this window
                        return (-1.0, 0.0);

                    }

                    debug!("Not false correlatiion, as count2 = {}", count2)
                }

                first = false;
                self.completed_period[period] = true;

                let periodicity = 1.0 - (count * 2) as SampleType / WINDOW_SIZE as SampleType;
                collector.collect(detected_period, periodicity, first_zc, second_zc);

            }
        }

        // println!("P: {}, f/P: {}, HI: {}", collector.period, collector.fractional_period, collector.harmonic_index);

        (collector.fractional_period / collector.harmonic_index as SampleType, collector.periodicity)
        // (collector.period as SampleType, collector.periodicity)

    }
}
