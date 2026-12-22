#![forbid(unsafe_code)]

use std::env;
use std::error::Error;

use adpcm_rs::{decode, encode, AdpcmState};
use hound::{SampleFormat, WavReader, WavWriter};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    let (input_path, output_path) = match args.as_slice() {
        [_, input, output] => (input, output),
        _ => {
            return Err(format!(
                "Usage: {} <input.wav> <output.wav>",
                args.first().map_or("adpcm-rs", String::as_str)
            )
            .into());
        }
    };

    let mut reader = WavReader::open(input_path)?;
    let spec = reader.spec();
    if spec.channels != 1 || spec.bits_per_sample != 16 || spec.sample_format != SampleFormat::Int {
        return Err(format!(
            "Expected 16-bit signed mono PCM WAV, got {} ch, {}-bit {:?}",
            spec.channels, spec.bits_per_sample, spec.sample_format
        )
        .into());
    }

    let samples: Vec<i16> = reader.samples::<i16>().collect::<Result<_, _>>()?;

    let mut enc_state = AdpcmState::default();
    let encoded = encode(&samples, &mut enc_state);

    let mut dec_state = AdpcmState::default();
    let decoded = decode(&encoded, samples.len(), &mut dec_state);

    let mut writer = WavWriter::create(output_path, spec)?;
    for &sample in &decoded {
        writer.write_sample(sample)?;
    }
    writer.finalize()?;

    println!(
        "Processed {} samples ({} bytes encoded) -> {}",
        samples.len(),
        encoded.len(),
        output_path
    );
    match calculate_snr_db(&samples, &decoded) {
        Some(snr) if snr.is_infinite() && snr.is_sign_positive() => {
            println!("SNR: inf dB (exact match)");
        }
        Some(snr) if snr.is_infinite() => {
            println!("SNR: -inf dB (zero signal with nonzero noise)");
        }
        Some(snr) => println!("SNR: {snr:.2} dB"),
        None => println!("SNR: N/A (empty input or length mismatch)"),
    }

    Ok(())
}

fn calculate_snr_db(original: &[i16], decoded: &[i16]) -> Option<f64> {
    if original.is_empty() || original.len() != decoded.len() {
        return None;
    }

    let signal_energy: f64 = original
        .iter()
        .map(|&s| {
            let x = f64::from(s);
            x * x
        })
        .sum();
    let noise_energy: f64 = original
        .iter()
        .zip(decoded.iter())
        .map(|(&o, &d)| {
            let err = f64::from(o) - f64::from(d);
            err * err
        })
        .sum();

    if noise_energy == 0.0 {
        return Some(f64::INFINITY);
    }
    if signal_energy == 0.0 {
        return Some(f64::NEG_INFINITY);
    }

    Some(10.0 * (signal_energy / noise_energy).log10())
}
