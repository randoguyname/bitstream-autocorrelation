use crate::constants::*;
use tracing::debug;

#[derive(Default)]
pub struct FrequencyMedianFilter {
    values: [SampleType; 3],
    index: u8
}

impl FrequencyMedianFilter {
    fn is_ordered(a: SampleType, b: SampleType, c: SampleType) -> bool {
        a <= b && b <= c
    }

    pub fn process(&mut self, value: SampleType) -> SampleType {
        assert!(value != 0.0); // a frequency of 0 makes no sense, and so this is used to calculate whether the values are set
        self.values[self.index as usize] = value;

        self.index += 1;
        if self.index >= 3 {
            self.index = 0;
        }

        if self.values[self.index as usize] == 0.0 { // this means it is unset: no incoming frequency should ever be 0
            value
        } else {
            debug!("Median filter values: {:?}", self.values);
            // find true median
            if FrequencyMedianFilter::is_ordered(self.values[0], self.values[1], self.values[2])
                || FrequencyMedianFilter::is_ordered(self.values[2], self.values[1], self.values[0]) { self.values[1] }
            else if FrequencyMedianFilter::is_ordered(self.values[0], self.values[2], self.values[1]) 
                || FrequencyMedianFilter::is_ordered(self.values[1], self.values[2], self.values[0]) { self.values[2] }
            else { self.values[0] }
        }
    }
}
