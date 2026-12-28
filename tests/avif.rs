use image::{codecs::avif::AvifEncoder, ExtendedColorType, ImageEncoder};

#[test]
fn avif_encoder_writes_color_and_alpha() {
    let pixels: Vec<u8> = (0..=255u8).flat_map(|v| [v, 255 - v, 42, v]).collect();
    let mut bytes = Vec::new();
    AvifEncoder::new_with_speed_quality(&mut bytes, 10, 80)
        .write_image(&pixels, 16, 16, ExtendedColorType::Rgba8)
        .unwrap();
    assert_eq!(&bytes[4..12], b"ftypavif");
    assert!(bytes.windows(4).any(|tag| tag == b"auxl"));
    assert!(bytes.windows(4).any(|tag| tag == b"mdat"));
}
