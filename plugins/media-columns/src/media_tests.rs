use super::*;

fn file(bytes: &[u8], name: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

#[test]
fn wav_duration_is_data_over_byte_rate() {
    let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    b.extend(16u32.to_le_bytes());
    b.extend([1, 0, 2, 0]);
    b.extend(44100u32.to_le_bytes());
    b.extend(176_400u32.to_le_bytes());
    b.extend([4, 0, 16, 0]);
    b.extend(b"data");
    b.extend(352_800u32.to_le_bytes());
    let (_d, path) = file(&b, "a.wav");
    assert_eq!(read(&path, "wav").duration, Some(2.0));
}

#[test]
fn flac_duration_comes_from_streaminfo() {
    let mut b = b"fLaC".to_vec();
    b.extend([0x80, 0, 0, 34]);
    let mut info = [0u8; 34];
    // 44100 Hz (20 bits), 2 channels, 16 bits, 88200 samples.
    info[10] = 0x0A;
    info[11] = 0xC4;
    info[12] = 0x42;
    info[13] = 0xF0;
    info[14..18].copy_from_slice(&88_200u32.to_be_bytes());
    b.extend(info);
    let (_d, path) = file(&b, "a.flac");
    assert_eq!(read(&path, "flac").duration, Some(2.0));
}

#[test]
fn mp4_duration_comes_from_mvhd() {
    let mut mvhd = vec![0u8; 8 + 4 + 16];
    let len = mvhd.len() as u32;
    mvhd[0..4].copy_from_slice(&len.to_be_bytes());
    mvhd[4..8].copy_from_slice(b"mvhd");
    mvhd[20..24].copy_from_slice(&1000u32.to_be_bytes());
    mvhd[24..28].copy_from_slice(&2500u32.to_be_bytes());
    let mut b = vec![0, 0, 0, 16];
    b.extend(b"ftypisom\0\0\0\0");
    b.extend(((8 + mvhd.len()) as u32).to_be_bytes());
    b.extend(b"moov");
    b.extend(mvhd);
    let (_d, path) = file(&b, "a.mp4");
    assert_eq!(read(&path, "mp4").duration, Some(2.5));
}

#[test]
fn constant_bit_rate_mp3_duration_comes_from_the_size() {
    // MPEG 1 Layer III, 128 kbit/s, 44.1 kHz, stereo; 32,000 bytes = 2 s.
    let mut b = vec![0xFF, 0xFB, 0x90, 0x00];
    b.resize(32_000, 0);
    let (_d, path) = file(&b, "a.mp3");
    assert_eq!(read(&path, "mp3").duration, Some(2.0));
}

#[test]
fn png_dimensions_come_from_the_header() {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    b.extend(640u32.to_be_bytes());
    b.extend(480u32.to_be_bytes());
    b.extend([8, 2, 0, 0, 0, 0, 0, 0, 0]);
    let (_d, path) = file(&b, "a.png");
    assert_eq!(read(&path, "png").dimensions, Some((640, 480)));
}

#[test]
fn durations_read_as_minutes_and_hours() {
    let mut s = String::new();
    format_duration(3723.0, &mut s);
    s.push(' ');
    format_duration(65.4, &mut s);
    assert_eq!(s, "1:02:03 1:05");
}

#[test]
fn mp4_video_size_comes_from_tkhd() {
    let mut tkhd = vec![0u8; 8 + 4 + 80];
    let len = tkhd.len() as u32;
    tkhd[0..4].copy_from_slice(&len.to_be_bytes());
    tkhd[4..8].copy_from_slice(b"tkhd");
    let end = tkhd.len();
    tkhd[end - 8..end - 4].copy_from_slice(&(320u32 << 16).to_be_bytes());
    tkhd[end - 4..end].copy_from_slice(&(240u32 << 16).to_be_bytes());
    let mut trak = ((8 + tkhd.len()) as u32).to_be_bytes().to_vec();
    trak.extend(b"trak");
    trak.extend(tkhd);
    let mut b = ((8 + trak.len()) as u32).to_be_bytes().to_vec();
    b.extend(b"moov");
    b.extend(trak);
    let (_d, path) = file(&b, "a.mov");
    assert_eq!(read(&path, "mov").dimensions, Some((320, 240)));
}
