
use crate::constants::{BitstreamType, VALUES_PER_WINDOW, BITS_PER_STREAM_ITEM};

pub struct Bitstream {
    pub bits: [BitstreamType; VALUES_PER_WINDOW],
}

impl Default for Bitstream {
    fn default() -> Self {
        Bitstream { 
            bits:  [0; VALUES_PER_WINDOW]
        }
    }
}

impl Bitstream {
    fn apply_bitmask(&mut self, index: usize, mask: usize, bit: bool) {
        if bit {
            self.bits[index] |= mask; // set bits with or
        } else {
            self.bits[index] &= !mask;
        }
    }

    pub fn set_range(&mut self, range: std::ops::Range<usize>, bit: bool) {
        let (mut index, shift) = self.get_pos(range.start);
        
        let length = range.end - range.start;

        let mut remaining_length = length;

        if length < BITS_PER_STREAM_ITEM - shift {
            // only do necessary bits on the first byte, then return

            let mut mask = usize::MAX.checked_shr((BITS_PER_STREAM_ITEM - shift - length) as u32).unwrap_or(0); // ensure left side is good

            mask &= usize::MAX.checked_shl(shift as u32).unwrap_or(0);

            self.apply_bitmask(index, mask, bit);

            return;
        }
        
        // otherwise, fill out the rest of this bit using similar methods as above

        let mask = usize::MAX.checked_shl(shift as u32).unwrap_or(0);

        self.apply_bitmask(index, mask, bit);


        remaining_length -= BITS_PER_STREAM_ITEM - shift;

        while remaining_length >= BITS_PER_STREAM_ITEM {
            index += 1;

            self.bits[index] = if bit { usize::MAX } else { 0 };

            remaining_length -= BITS_PER_STREAM_ITEM;
        }

        // now, fill the last bit if needed

        if remaining_length > 0 {
            index += 1;

            let mask = usize::MAX.checked_shr((BITS_PER_STREAM_ITEM - remaining_length) as u32).unwrap_or(0);

            self.apply_bitmask(index, mask, bit);
        }

        
        
    }

    pub fn get_pos(&self, pos: usize) -> (usize, usize) {
        (pos / BITS_PER_STREAM_ITEM, pos % BITS_PER_STREAM_ITEM)
    }

    pub fn clear(&mut self) {
        for index in 0..VALUES_PER_WINDOW {
            self.bits[index] = 0;
        }
    }
}    
