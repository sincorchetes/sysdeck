use super::*;

const RED_SQUARE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#ff0000"/></svg>"##;

fn written(name: &str, content: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("sysdeck-tray-{}-{name}.svg", std::process::id()));
    std::fs::write(&path, content).unwrap();
    path
}

fn at(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let start = ((y * image.width + x) * 4) as usize;
    image.pixels[start..start + 4].try_into().unwrap()
}

#[test]
fn an_svg_is_drawn_at_the_side_of_its_own_and_its_colors_are_as_the_screen_reads_them() {
    let path = written("red", RED_SQUARE);
    let image = Image::from_svg(&path);
    std::fs::remove_file(&path).unwrap();
    let image = image.unwrap();
    assert_eq!((image.width, image.height), (SVG_SIDE, SVG_SIDE));
    assert_eq!(at(&image, 32, 32), [0, 0, 255, 255]);
}

#[test]
fn what_the_drawing_leaves_clear_is_clear_and_a_picture_that_is_not_square_keeps_its_shape() {
    let wide = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="10"><rect width="40" height="10" fill="#00ff00"/></svg>"##;
    let path = written("wide", wide);
    let image = Image::from_svg(&path);
    std::fs::remove_file(&path).unwrap();
    let image = image.unwrap();
    assert_eq!(at(&image, 32, 32), [0, 255, 0, 255]);
    assert_eq!(at(&image, 32, 2)[3], 0, "above the picture");
    assert_eq!(at(&image, 32, 61)[3], 0, "below the picture");
}

#[test]
fn what_is_not_an_svg_or_is_too_large_is_refused() {
    let text = written("text", "not an svg");
    assert_eq!(Image::from_svg(&text), None);
    std::fs::remove_file(&text).unwrap();
    let large = written("large", &" ".repeat(MOST_FILE as usize + 1));
    assert_eq!(Image::from_svg(&large), None);
    std::fs::remove_file(&large).unwrap();
    assert_eq!(Image::from_svg(Path::new("/nonexistent/icon.svg")), None);
    assert_eq!(Image::from_svg(Path::new("/")), None);
}

#[test]
fn a_picture_the_svg_points_at_is_not_read() {
    let secret = written("secret", RED_SQUARE);
    let drawing = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="8" height="8"><image width="8" height="8" xlink:href="{}"/></svg>"#,
        secret.display()
    );
    let path = written("points", &drawing);
    let image = Image::from_svg(&path);
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_file(&secret).unwrap();
    // The drawing is valid, and has nothing in it.
    assert!(image.is_some_and(|i| i.pixels.chunks(4).all(|p| p[3] == 0)));
}

#[test]
fn bytes_are_a_png_or_an_svg_by_what_they_say_and_nothing_else_is_read() {
    let svg = Image::from_bytes(RED_SQUARE.as_bytes()).unwrap();
    assert_eq!(at(&svg, 32, 32), [0, 0, 255, 255]);
    let padded = format!("\n  \t{RED_SQUARE}");
    assert!(Image::from_bytes(padded.as_bytes()).is_some());

    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 1, 1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&[0, 0, 255, 255])
        .unwrap();
    assert_eq!(Image::from_bytes(&png).unwrap().pixels, [255, 0, 0, 255]);

    // A JPEG and a GIF, text, nothing, and what is only blank.
    assert_eq!(Image::from_bytes(b"\xff\xd8\xff\xe0\x00\x10JFIF"), None);
    assert_eq!(Image::from_bytes(b"GIF89a\x01\x00\x01\x00"), None);
    assert_eq!(Image::from_bytes(b"not a picture"), None);
    assert_eq!(Image::from_bytes(b""), None);
    assert_eq!(Image::from_bytes(b"   \n"), None);
    // Xml that is not a drawing, and a drawing that is too large.
    assert_eq!(Image::from_bytes(b"<html></html>"), None);
    let large = format!("<svg>{}</svg>", " ".repeat(MOST_FILE as usize));
    assert_eq!(Image::from_bytes(large.as_bytes()), None);
}
