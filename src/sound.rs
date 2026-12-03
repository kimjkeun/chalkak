//! 캡쳐 효과음. 소리 파일을 따로 두지 않고 "띵" 하는 맑은 알림음을 계산해서 만든다.

use std::sync::OnceLock;

const SAMPLE_RATE: u32 = 44_100;
/// 전체 길이.
const LENGTH_MS: u32 = 380;
/// 가장 큰 순간의 크기 (1.0이 최대).
const VOLUME: f32 = 0.28;
/// 기본음의 높이(Hz). 높은 미(E6).
const PITCH: f32 = 1318.5;
/// 소리가 시작할 때 커지는 시간과 끝에서 사라지는 시간(초). 뚝 끊기는 잡음을 막는다.
const ATTACK: f32 = 0.003;
const RELEASE: f32 = 0.02;

/// 알림음을 이루는 배음 하나.
struct Partial {
    /// 기본음의 몇 배 높이인지.
    ratio: f32,
    gain: f32,
    /// 소리가 줄어드는 빠르기(초). 높은 배음일수록 빨리 사라져야 맑게 들린다.
    decay: f32,
}

/// 종소리처럼 들리도록 높은 배음을 살짝 어긋나게 섞는다.
const PARTIALS: [Partial; 3] = [
    Partial { ratio: 1.0, gain: 1.0, decay: 0.085 },
    Partial { ratio: 2.0, gain: 0.32, decay: 0.05 },
    Partial { ratio: 3.01, gain: 0.12, decay: 0.028 },
];

/// 알림음의 파형 (-1.0 ~ 1.0).
fn chime_samples() -> Vec<f32> {
    let count = (SAMPLE_RATE * LENGTH_MS / 1000) as usize;
    let length = count as f32 / SAMPLE_RATE as f32;
    let mut samples: Vec<f32> = (0..count)
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            let tone: f32 = PARTIALS
                .iter()
                .map(|p| (std::f32::consts::TAU * PITCH * p.ratio * t).sin() * p.gain * (-t / p.decay).exp())
                .sum();
            let fade_in = (t / ATTACK).min(1.0);
            let fade_out = ((length - t) / RELEASE).min(1.0);
            tone * fade_in * fade_out
        })
        .collect();
    let peak = samples.iter().fold(0.0f32, |max, s| max.max(s.abs())).max(f32::EPSILON);
    for sample in &mut samples {
        *sample = *sample / peak * VOLUME;
    }
    samples
}

/// 알림음을 WAV 파일 형식(16비트, 모노)으로 만든다.
fn chime_wav() -> Vec<u8> {
    let samples = chime_samples();
    let data_len = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // fmt 덩어리 크기
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // 모노
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // 초당 바이트
    wav.extend_from_slice(&2u16.to_le_bytes()); // 샘플 하나의 바이트
    wav.extend_from_slice(&16u16.to_le_bytes()); // 비트
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&((sample * i16::MAX as f32) as i16).to_le_bytes());
    }
    wav
}

/// 캡쳐 효과음을 낸다. 소리가 끝나길 기다리지 않고 바로 돌아온다.
/// 소리 장치가 없는 등 재생하지 못해도 캡쳐에는 지장이 없으므로 조용히 넘어간다.
pub fn play_capture() {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // 재생이 끝날 때까지 메모리가 살아 있어야 해서 프로그램이 끝날 때까지 들고 있는다.
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    let wav = WAV.get_or_init(chime_wav);
    // SAFETY: SND_MEMORY일 때 첫 인자는 WAV 데이터의 주소이고, 그 데이터는 static이라 계속 유효하다.
    unsafe {
        PlaySoundW(wav.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_matches_data() {
        let wav = chime_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(&wav[36..40], b"data");
        let riff_len = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
        let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(riff_len, wav.len() - 8);
        assert_eq!(data_len, wav.len() - 44);
        assert_eq!(data_len, (SAMPLE_RATE * LENGTH_MS / 1000) as usize * 2);
    }

    #[test]
    fn starts_and_ends_quietly() {
        let samples = chime_samples();
        let peak = samples.iter().fold(0.0f32, |max, s| max.max(s.abs()));
        assert!((peak - VOLUME).abs() < 0.001, "최대 크기: {peak}");
        // 처음과 끝이 뚝 끊겨 틱 소리가 나지 않아야 한다.
        assert!(samples[0].abs() < 0.001);
        let tail = &samples[samples.len() - 200..];
        assert!(tail.iter().all(|s| s.abs() < 0.01));
    }

    #[test]
    fn rings_at_the_pitch_and_fades() {
        let samples = chime_samples();
        let at = |ms: u32| (SAMPLE_RATE * ms / 1000) as usize;
        let loudest = |from_ms: u32, to_ms: u32| {
            samples[at(from_ms)..at(to_ms)].iter().fold(0.0f32, |max, s| max.max(s.abs()))
        };
        // 시작하자마자 가장 크고, 갈수록 작아진다.
        assert!(loudest(0, 30) > loudest(100, 130));
        assert!(loudest(100, 130) > loudest(250, 280));
        // 기본음이 남는 구간에서 0을 지나는 횟수로 높이를 확인한다 (한 주기에 두 번).
        let window = &samples[at(150)..at(250)];
        let crossings = window.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count() as f32;
        let measured = crossings / 2.0 / 0.1;
        assert!((measured - PITCH).abs() < 30.0, "측정한 높이: {measured}Hz");
    }
}
