// To implement BACF:
// 1. Process the incoming signal into high/low using hysteresis, appending to a bitstream
// 1a. During this process, store information on the zero-crossings, including width, 
//     peak height and initial crossing boundaries (used later for subsampling)
// 2. Perform ACF on the bitstream using XOR, only checking periods which equate to the gaps
//    between significant zero-crossings (where the peak is above a certain relative thresh.)
// 2a. Perform the following checks on incoming ACF counts:
//      1. If this is the first count, accept it
//      2. If this incoming period is wider (lower) than the current accepted one, perform
//         a check to see if this value is a subharmonic:
//      2a. Find out which harmonic it may be by rounding incoming / accepted period
//      2b. If the difference between the incoming period divided by its subharmonic index
//          is outside the given threshold, end the subharmonic check and go to {default}
//      2c. If the incoming value has a worse periodicity than the stored value, discard incoming
//          and end the check
//      2d. If the periodicities of the incoming and accepted harmonics are within a given
//          threshold, then the fundamental frequency is the same, but this harmonic is
//          a more accurate way of calculating this. Therefore, store the harmonic index and
//          fractional period of the incoming count to better calculate the period later.
//      2e. If these periodicities are not within the given threshold, then this suggests that
//          incoming is a different (and more correct) estimate of the frequency fundamental.
//          Accept it, completely discarding the previously accepted fundamental.
//      3. (default): If the incoming count's periodicity is better than the accepted one, save
//         the incoming value.
// 3. (Post-processing) Perform the following checks on incoming frequencies, comparing them to
//    frequencies from previous samples:
//     0. Each frame, incremement a counter for how many frames since the last actual pitch shift
//     1. If the incoming frequency is within 1/2 semitone of the accepted, store incoming
//     2. If it has been more than 2 frames since the last shift, check to see whether incoming
//        is a harmonic or sub-harmonic (errantly) of accepted. If after multiplying or dividing
//        incoming by its estimated harmonic index it is within half a semitone of the accepted,
//        use the harmonic index and incoming to calculate a new accepted similar to the previous.
//     3. If nothing else has confirmed the discrepency, check whether it is a valid shift 
//        candidate by ensuring the periodicity is above a certain periodicity shift threshold. 
//        If not, reject the value.
//     4. If a shift candidate meets a more restrictive shift threshold, accept it immediately.
//     5. If not, calculate a separate period estimate based on the distance between zero-crossings
//        with "similar" peak amplitudes and widths within a certain tolerance. Process this
//        estimate like any other incoming period. If it is not classed as a "shift", accept it
//        immediately. Else, accept whichever is closer to the currently accepted frequency 

pub mod constants;
mod bitstream;
mod median;
mod period_detector;
mod zero_crossing;
pub mod pitch_detector;

#[cfg(test)]
mod tests {
    // use crate::constants::*;
    use tracing::{debug};
    use super::pitch_detector::*;
    use super::constants::*;
    use cpal::{traits::{DeviceTrait, HostTrait, StreamTrait}};
    
    use tokio::sync::mpsc;

    use creak::Decoder;
    use tracing::{Level, info};

    fn error_callback(err: cpal::StreamError) {
        eprintln!("an error occurred on stream: {err}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_with_microphone() {
        let host = cpal::default_host();
        let input_device = host.default_input_device().expect("Failed to get input device");
        println!("{:?}", input_device.description());
        let input_config = input_device.default_input_config().expect("Failed to get device config.");
        println!("{}", input_config.sample_format());

        let mut pd = PitchDetector::new(input_config.sample_rate() as usize);

        let (tx1, mut rx1) = mpsc::channel::<Vec<SampleType>>(32);

        let mut buffer: [SampleType; WINDOW_SIZE] = [0.0; WINDOW_SIZE];
        let mut ptr = 0;

        let subscriber = tracing_subscriber::FmtSubscriber::new();
        tracing::subscriber::set_global_default(subscriber).expect("Failed to set logging subscriber");


        let listener = tokio::spawn(async move {
            while let Some(data) = rx1.recv().await {
                for sample in data {
                    buffer[ptr] = sample;
                    ptr += 1;

                    if ptr >= WINDOW_SIZE {
                        let start = tokio::time::Instant::now();
                        let f = match pd.process(buffer) {
                            Ok(v) => v,
                            Err(opt) => opt.unwrap_or(-1.0),
                        };
                        let end = tokio::time::Instant::now();
                        info!("Frequency: {}hZ | Execution time: {:?}", f, (end - start));

                        ptr = 0;
                    }
                }
            
            }
        });

        let data_callback = move |data: &[f32], _:&_| {
            tx1.blocking_send(Vec::from(data)).expect("Failed to pass data from audio thread");
        };

        let input_stream = input_device.build_input_stream(&input_config.into(), data_callback, error_callback, None).unwrap();
        
        const TEST_DURATION: u64 = 20;
        
        input_stream.play().expect("Failed to play");
        println!("Playing for {} seconds...", TEST_DURATION);
        tokio::time::sleep(std::time::Duration::from_secs(TEST_DURATION)).await;
        listener.abort();
        println!("Done.");
        drop(input_stream);
    }

    #[test]
    fn test_from_file() {
        tracing_subscriber::fmt()
            .with_max_level(Level::DEBUG)
            .init();
        from_file("test-files/test-246-guitar.mp3");
    }

    #[test]
    fn test_from_files() {
        const PATH: &str = "test-files/";

        tracing_subscriber::fmt()
            .with_max_level(Level::INFO)
            .init();
        // tracing::subscriber::set_global_default(subscriber).expect("Failed to set logging subscriber");

        for entry in std::fs::read_dir(PATH).unwrap() {
            if let Ok(file) = entry 
                && let Ok(ftype) = file.file_type()
                && ftype.is_file()  {
                
                let path = file.path();

                if let Some(path_str) = path.to_str() {
                    println!("Processing {}:", path_str);
                    from_file(path_str); 
                    println!("\n");
                } else {
                    eprintln!("Failed to acces path string for {:?}", path);
                }


            } else {
                eprintln!("Some error occured reading files");
            }
        }
    }

    fn from_file(filename: &str) {
        // const FILENAME: &str = "test.mp3";

        let mut buf: [SampleType; WINDOW_SIZE] = [0.0; WINDOW_SIZE];
        let mut sample_index = 0;

        match Decoder::open(filename) {
            Ok(decoder) => {
                let sample_rate = decoder.info().sample_rate();

                let mut pd = PitchDetector::new(sample_rate as usize);
                let mut frequencies = Vec::new();
                info!("{} has sample rate {}", filename, sample_rate);

                let mut err_count = 0;

                if let Ok(sample_iter) = decoder.into_samples() {
                    for sample_i in sample_iter { 
                        if let Ok(sample) = sample_i {
                            buf[sample_index] = sample;
                            sample_index += 1;
        
                            if sample_index >= WINDOW_SIZE - 1 {
                                // do stuff
                                match pd.process(buf) {
                                    Ok(value) => {
                                        frequencies.push(value);
                                        debug!("Found Frequency: {}\n\n", value);
                                    },
                                    Err(_) => {
                                        err_count += 1;
                                        debug!("Failed to find frequency\n\n");
                                    },
                                };
        
                                sample_index = 0;
                            }
                        } else {
                            eprintln!("Sample error");
                            break;
                        }
                    }
                } else {
                    eprintln!("Failed to get sample iterator");
                    return;
                }

                fn get_ptcl(freq: &[SampleType], pctl: f64) -> SampleType {
                    assert!(pctl > 0.0 && pctl < 1.0);

                    let final_idx = freq.len() - 1;

                    let idx_value = pctl * final_idx as f64;

                    let leftside = idx_value.floor();

                    if leftside == idx_value {
                        return freq[idx_value as usize];
                    }

                    // let rightside = leftside + 1;

                    let rightside_bias = idx_value - leftside; // in range 0..1

                    freq[leftside as usize] * (1.0 - rightside_bias as f32) + freq[leftside as usize + 1] * rightside_bias as f32
                }

                let sum: SampleType = frequencies.iter().sum();

                let mean = sum / frequencies.len() as SampleType;

                frequencies.sort_unstable_by(f32::total_cmp);

                let median = get_ptcl(&frequencies, 0.5);

                let min = frequencies.first().unwrap();

                let max = frequencies.last().unwrap();

                let pctl_25 = get_ptcl(&frequencies, 0.25);
                let pctl_75 = get_ptcl(&frequencies, 0.75);

                let iqr = pctl_75 - pctl_25;

                let (iqr_sum, iqr_num) = frequencies.iter().fold((0.0, 0), |(acc, num), curr| {
                    if *curr >= pctl_25 && *curr <= pctl_75 {
                        (acc + curr, num + 1)
                    } else {
                        (acc, num)
                    }
                });

                let iqr_mean = iqr_sum / iqr_num as SampleType;

                println!("Found {} frequencies | Error count: {}", frequencies.len(), err_count);
                println!("Mean: {} | Median: {} | Min: {} | Max: {} | IQR: {} | IQR Mean: {}", mean, median, min, max, iqr, iqr_mean);
            },
            Err(e) => {
                eprintln!("Decode Error: {}", e);
            }
        }

    }
}
