//! Tests for the vello_cpu whole-viewport raster (`raster_scaled`) —
//! VelloCpuRenderer runs on native too, so these run in `cargo test`.

use super::raster_scaled;
use imaging::Painter;
use imaging::record::Scene;

fn red_rect_scene() -> Scene {
    let mut scene = Scene::default();
    let mut painter = Painter::new(&mut scene);
    painter.fill_rect(kurbo::Rect::new(0.0, 0.0, 10.0, 10.0), peniko::Color::from_rgba8(255, 0, 0, 255));
    scene
}

fn pixel(img: &imaging::RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    [img.data[i], img.data[i + 1], img.data[i + 2], img.data[i + 3]]
}

#[test]
fn filled_rect_rasterizes_to_its_color() {
    let img = raster_scaled(&red_rect_scene(), 10, 10, 1.0).expect("raster ok");
    assert_eq!((img.width, img.height), (10, 10));
    assert_eq!(pixel(&img, 5, 5), [255, 0, 0, 255], "rect interior is red");
}

#[test]
fn scale_multiplies_dimensions() {
    // scale 2.0 maps the 10×10 scene rect onto a 20×20 surface.
    let img = raster_scaled(&red_rect_scene(), 20, 20, 2.0).expect("raster ok");
    assert_eq!((img.width, img.height), (20, 20));
    assert_eq!(pixel(&img, 15, 15), [255, 0, 0, 255], "scaled rect interior is red");
}

#[test]
fn empty_scene_is_transparent() {
    let img = raster_scaled(&Scene::default(), 10, 10, 1.0).expect("raster ok");
    assert_eq!(pixel(&img, 5, 5)[3], 0, "nothing drawn → alpha 0");
}
