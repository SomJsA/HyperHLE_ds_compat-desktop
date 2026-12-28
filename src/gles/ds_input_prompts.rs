//! CC0 Kenney input sprites, packed once and cached by the owning GL context.
//! Geometry follows verified native widget bounds in 480x320 coordinates.
use super::{gles11_raw as gl, GLES};
use crate::{ds_frontend_controller as ui, image::Image};

const ATLAS: &[u8] = include_bytes!("../../tools/pc-runtime/assets/input-prompts/atlas.png");
const SIZE: (u32, u32) = (512, 384);
// English labels live in a taller sheet; every icon keeps its coordinates.
const ATLAS_EN: &[u8] = include_bytes!("../../tools/pc-runtime/assets/input-prompts/atlas-en.png");
const EN_SIZE: (u32, u32) = (512, 436);

fn english_ui() -> bool {
    if let Ok(language) = std::env::var("TOUCHHLE_DS_TEXT_LANGUAGE") {
        return !language.to_ascii_lowercase().starts_with("zh");
    }
    std::env::var("TOUCHHLE_DS_UI_LANGUAGE")
        .map(|value| value.to_ascii_lowercase().starts_with("en"))
        .unwrap_or(false)
}

fn atlas() -> (&'static [u8], (u32, u32)) {
    if english_ui() { (ATLAS_EN, EN_SIZE) } else { (ATLAS, SIZE) }
}

#[derive(Clone, Copy)]
enum Icon {
    E,
    Q,
    Escape,
    Enter,
    Alt,
    A,
    X,
    Arrows,
    Dpad,
    Select,
    Delete,
    Start,
    Press,
    Continue,
}
impl Icon {
    fn pixels(self, english: bool) -> [f32; 4] {
        match self {
            Self::E => [8., 8., 96., 96.],
            Self::Q => [120., 8., 96., 96.],
            Self::Escape => [448., 8., 64., 96.],
            Self::Enter => [232., 8., 96., 96.],
            Self::Alt => [448., 264., 64., 60.],
            Self::A => [344., 8., 96., 96.],
            Self::X => [8., 120., 96., 96.],
            Self::Arrows => [120., 120., 192., 128.],
            Self::Dpad => [320., 120., 96., 96.],
            Self::Select if english => [232., 264., 154., 60.],
            Self::Select => [420., 142., 88., 60.],
            Self::Delete => [8., 264., 96., 96.],
            Self::Start => [120., 264., 96., 64.],
            Self::Press if english => [8., 372., 149., 60.],
            Self::Press => [232.,264.,40.,60.],
            // The label starts at x=272; the old x=232 crop started inside the
            // preceding "按" sprite, so the prompt read "按 E 按以继续".
            Self::Continue if english => [165., 372., 270., 60.],
            Self::Continue => [272.,264.,176.,60.],
        }
    }
    fn width(self, height: f32, english: bool) -> f32 {
        let r = self.pixels(english);
        height * r[2] / r[3]
    }
}

fn sprite(
    vertices: &mut Vec<f32>,
    uv: &mut Vec<f32>,
    icon: Icon,
    x: f32,
    y: f32,
    h: f32,
    english: bool,
    size: (u32, u32),
) {
    let w = icon.width(h, english);
    let r = icon.pixels(english);
    let (left, right) = (x / 240. - 1., (x + w) / 240. - 1.);
    let (top, bottom) = (1. - y / 160., 1. - (y + h) / 160.);
    vertices.extend_from_slice(&[
        left, top, right, top, right, bottom, left, top, right, bottom, left, bottom,
    ]);
    let (u0, u1) = (
        (r[0] + 0.5) / size.0 as f32,
        (r[0] + r[2] - 0.5) / size.0 as f32,
    );
    let (v0, v1) = (
        (r[1] + 0.5) / size.1 as f32,
        (r[1] + r[3] - 0.5) / size.1 as f32,
    );
    uv.extend_from_slice(&[u0, v0, u1, v0, u1, v1, u0, v0, u1, v1, u0, v1]);
}

fn geometry() -> (Vec<f32>, Vec<f32>) {
    let english = english_ui();
    let (_, size) = atlas();
    let (controls, navigation) = ui::prompt_controls();
    let (mut vertices, mut uv) = (Vec::new(), Vec::new());
    let keyboard=ui::keyboard_hints();
    let confirm: &[Icon] = if keyboard { &[Icon::E, Icon::Enter] } else { &[Icon::A] };
    if ui::loading_active() {
        if ui::loading_prompt_visible() {
            let icons = std::iter::once(Icon::Press)
                .chain(confirm.iter().copied())
                .chain(std::iter::once(Icon::Continue));
            let width = icons.clone().map(|icon| icon.width(14., english) + 4.).sum::<f32>() - 4.;
            let mut x = 240. - width / 2.;
            for icon in icons {
                sprite(&mut vertices, &mut uv, icon, x, 296., 14., english, size);
                x += icon.width(14., english) + 4.;
            }
        }
        return (vertices, uv);
    }
    if ui::pause_menu() {
        if crate::ds_host_overlay::has_pause_font() { return (vertices, uv); }
        let icons: &[Icon] = if keyboard { &[Icon::Escape] } else { &[Icon::Start] };
        let height = 12.;
        let width: f32 = icons.iter().map(|icon| icon.width(height, english) + 3.).sum::<f32>() - 3.;
        let mut x = 240. - width / 2.;
        for icon in icons {
            // Leave a safe-area margin below the prompt row so the full
            // Continue/Alt labels remain visible on the native pause HUD.
            sprite(&mut vertices, &mut uv, *icon, x, 294., height, english, size);
            x += icon.width(height, english) + 3.;
        }
        return (vertices, uv);
    }
    for (rect,cancel) in controls {
        let icons:&[Icon]=if cancel {if keyboard {&[Icon::Q]}else{&[Icon::X]}}else{confirm};
        let width=icons.iter().map(|i|i.width(14., english)+4.).sum::<f32>()-4.;
        let at=ui::key_row_anchor_width(rect,cancel,width);let mut x=at.x;
        for &icon in icons {sprite(&mut vertices,&mut uv,icon,x,at.y,14., english, size);x+=icon.width(14., english)+4.;}
    }
    if let Some(rect)=ui::delete_rect() {
        let icon=if keyboard {Icon::Delete}else{Icon::Start};
        let at=ui::key_row_anchor_width(rect,false,icon.width(14., english));
        sprite(&mut vertices,&mut uv,icon,at.x,at.y,14., english, size);
    }
    if let Some(rect) = navigation {
        let h = 12.;
        let direction=if keyboard {Icon::Arrows}else{Icon::Dpad};
        let width = direction.width(h, english) + Icon::Select.width(h, english) + 5.;
        let (x, y) = if ui::home_page() {(420.,216.)}
        else if ui::modal_active() { (170.,292.) }
        else if rect[1]>=250. && rect[2]<=160. { (210.,249.) }
        else if rect[3] > 65. {
            (
                rect[0] + rect[2] / 2. - width / 2.,
                if rect[1] + rect[3] + h + 6. <= 317. {
                    rect[1] + rect[3] + 6.
                } else {
                    rect[1] - h - 6.
                },
            )
        } else if rect[2] >= 180. {
            (
                rect[0] + rect[2] - width - 12.,
                rect[1] + rect[3] / 2. - h / 2.,
            )
        } else if rect[0] + rect[2] + width + 6. <= 477. {
            (rect[0] + rect[2] + 6., rect[1] + rect[3] / 2. - h / 2.)
        } else {
            (rect[0] - width - 6., rect[1] + rect[3] / 2. - h / 2.)
        };
        let mut x = x.clamp(3., 477. - width);
        let y = y.clamp(3., 305.);
        for icon in [direction, Icon::Select] {
            sprite(&mut vertices, &mut uv, icon, x, y, h, english, size);
            x += icon.width(h, english) + 5.;
        }
    }
    (vertices, uv)
}

fn image(sheet: &'static [u8], size: (u32, u32)) -> Result<Image, String> {
    let external = std::env::var_os("TOUCHHLE_DS_INPUT_ATLAS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.join("assets/input-prompts/atlas.png")))
        });
    if let Some(path) = external.filter(|p| p.metadata().is_ok_and(|m| m.len() <= 4 * 1024 * 1024))
    {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(image) = Image::from_bytes(&bytes) {
                if image.dimensions() == size {
                    return Ok(image);
                }
            }
        }
    }
    Image::from_bytes(sheet)
}

// Rasterize once on texture creation. The old English sheet still contains
// “选择” at the Chinese UVs. Leave both the key sprites and Chinese UVs alone.
fn write_playstation_buttons(sheet: &mut Image, english: bool) {
    let font = rusttype::Font::try_from_bytes(include_bytes!("../../touchHLE_fonts/NotoSansJP-Regular.otf"))
        .expect("bundled prompt font");
    write_cell(sheet, Icon::Start.pixels(english), "Options", &font);
    // The atlas cells are 96px square. A font's multiplication sign is much
    // smaller than its em square, so draw the two face buttons at cell scale.
    let stride = sheet.dimensions().0 as usize * 4;
    let pixels = sheet.pixels_mut();
    for icon in [Icon::A, Icon::X] {
        let [left, top, w, h] = icon.pixels(english).map(|v| v as usize);
        for y in 0..h {
            for x in 0..w {
                let dx = (x as f32 + 0.5 - w as f32 / 2.).abs();
                let dy = (y as f32 + 0.5 - h as f32 / 2.).abs();
                let radius = dx.hypot(dy);
                let symbol = match icon {
                    Icon::A => (dx - dy).abs() <= 3. && dx.max(dy) < 23.,
                    _ => (dx.max(dy) - 20.).abs() <= 3.,
                };
                let rgba = if symbol || (radius - 41.).abs() < 2.5 {
                    [183, 237, 243, 255]
                } else if radius < 41. {
                    [5, 17, 23, 240]
                } else {
                    [0; 4]
                };
                let offset = (top + y) * stride + (left + x) * 4;
                pixels[offset..offset + 4].copy_from_slice(&rgba);
            }
        }
    }
}

fn write_cell(sheet: &mut Image, bounds: [f32; 4], word: &str, font: &rusttype::Font<'_>) {
    use rusttype::{point, Scale};
    let stride = sheet.dimensions().0 as usize * 4;
    let pixels = sheet.pixels_mut();
    let [x, y, w, h] = bounds.map(|v| v as usize);
    let start = y * stride + x * 4;
    for row in 0..h {
        let at = start + row * stride;
        pixels[at..at + w * 4].fill(0);
    }
    if word.is_empty() { return; }
    let mut size = 60.0;
    while size >= 8.0 {
        let glyphs: Vec<_> = font.layout(word, Scale::uniform(size), point(0., 0.)).collect();
        let bounds = glyphs.iter().filter_map(|g| g.pixel_bounding_box()).reduce(|mut a, b| {
            a.min.x = a.min.x.min(b.min.x);
            a.min.y = a.min.y.min(b.min.y);
            a.max.x = a.max.x.max(b.max.x);
            a.max.y = a.max.y.max(b.max.y);
            a
        });
        let Some(bounds) = bounds else { break };
        if bounds.width() + 4 > w as i32 || bounds.height() + 4 > h as i32 {
            size -= 1.;
            continue;
        }
        let dx = (w as i32 - bounds.width()) / 2 - bounds.min.x;
        let dy = (h as i32 - bounds.height()) / 2 - bounds.min.y;
        for glyph in glyphs {
            if let Some(b) = glyph.pixel_bounding_box() {
                glyph.draw(|gx, gy, coverage| {
                    let col = (dx + b.min.x + gx as i32) as usize;
                    let row = (dy + b.min.y + gy as i32) as usize;
                    let at = start + row * stride + col * 4;
                    // GL_ONE expects premultiplied RGBA.
                    let rgba = [183., 237., 243., 255.].map(|c| (c * coverage).round() as u8);
                    pixels[at..at + 4].copy_from_slice(&rgba);
                });
            }
        }
        break;
    }
}

fn write_select_label(sheet: &mut Image) {
    use rusttype::{point, Font, Scale};
    let font = Font::try_from_bytes(include_bytes!(
        "../../touchHLE_fonts/LiberationSans-Regular.ttf"
    ))
    .expect("bundled prompt font");
    let [x, y, w, h] = Icon::Select.pixels(true).map(|v| v as usize);
    let stride = sheet.dimensions().0 as usize * 4;
    let pixels = sheet.pixels_mut();
    let start = (y * stride) + x * 4;
    for row in 0..h {
        let at = start + row * stride;
        pixels[at..at + w * 4].fill(0);
    }
    for glyph in font.layout("Select", Scale::uniform(58.), point(4., 48.)) {
        if let Some(bounds) = glyph.pixel_bounding_box() {
            glyph.draw(|gx, gy, coverage| {
                let col = (bounds.min.x + gx as i32) as usize;
                let row = (bounds.min.y + gy as i32) as usize;
                if col < w && row < h {
                    let at = start + row * stride + col * 4;
                    // GL_ONE blending expects premultiplied RGBA.
                    let rgba = [183., 237., 243., 255.].map(|c| (c * coverage).round() as u8);
                    pixels[at..at + 4].copy_from_slice(&rgba);
                }
            });
        }
    }
}

/// Existing present callers restore guest GL state. Atlas names are never
/// shared across unshared contexts and disappear when their context is freed.
pub(super) unsafe fn draw(gles: &mut dyn GLES) {
    let (sheet_bytes, sheet_size) = atlas();
    let (vertices, uv) = geometry();
    if vertices.is_empty() {
        return;
    }
    let Some(cached) = gles.input_prompt_atlas().map(|slot| *slot) else {
        return;
    };
    if cached == Some(0) {
        return;
    }
    let mut binding = 0;
    let mut unpack = 0;
    gles.GetIntegerv(gl::TEXTURE_BINDING_2D, &mut binding);
    gles.GetIntegerv(gl::UNPACK_ALIGNMENT, &mut unpack);
    gles.PixelStorei(gl::UNPACK_ALIGNMENT, 1);
    let texture = if let Some(texture) = cached {
        texture
    } else {
        let mut image = match image(sheet_bytes, sheet_size) {
            Ok(image) => image,
            Err(error) => {
                echo!("[DSinput-atlas] decode failed: {error}");
                *gles.input_prompt_atlas().unwrap() = Some(0);
                gles.PixelStorei(gl::UNPACK_ALIGNMENT, unpack);
                return;
            }
        };
        if sheet_size == EN_SIZE {
            write_select_label(&mut image);
        }
        if ui::prompt_style() == ui::PromptStyle::PlayStation {
            write_playstation_buttons(&mut image, sheet_size == EN_SIZE);
        }
        let mut texture = 0;
        gles.GenTextures(1, &mut texture);
        gles.BindTexture(gl::TEXTURE_2D, texture);
        for p in [gl::TEXTURE_MIN_FILTER, gl::TEXTURE_MAG_FILTER] {
            gles.TexParameteri(gl::TEXTURE_2D, p, gl::LINEAR as _);
        }
        for p in [gl::TEXTURE_WRAP_S, gl::TEXTURE_WRAP_T] {
            gles.TexParameteri(gl::TEXTURE_2D, p, gl::CLAMP_TO_EDGE as _);
        }
        gles.TexImage2D(
            gl::TEXTURE_2D,
            0,
            gl::RGBA as _,
            sheet_size.0 as _,
            sheet_size.1 as _,
            0,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            image.pixels().as_ptr().cast(),
        );
        let error = gles.GetError();
        if error != gl::NO_ERROR {
            gles.DeleteTextures(1, &texture);
            *gles.input_prompt_atlas().unwrap() = Some(0);
            gles.BindTexture(gl::TEXTURE_2D, binding as _);
            gles.PixelStorei(gl::UNPACK_ALIGNMENT, unpack);
            echo!("[DSinput-atlas] upload failed error={error:#x}");
            return;
        }
        *gles.input_prompt_atlas().unwrap() = Some(texture);
        echo!("[DSinput-atlas] cached 512x256 texture; native control anchors");
        texture
    };
    gles.BindTexture(gl::TEXTURE_2D, texture);
    gles.DisableClientState(gl::COLOR_ARRAY);
    gles.EnableClientState(gl::VERTEX_ARRAY);
    gles.EnableClientState(gl::TEXTURE_COORD_ARRAY);
    gles.Enable(gl::TEXTURE_2D);
    gles.Enable(gl::BLEND);
    gles.BlendFunc(gl::ONE, gl::ONE_MINUS_SRC_ALPHA);
    gles.MatrixMode(gl::TEXTURE);
    gles.LoadIdentity();
    gles.MatrixMode(gl::MODELVIEW);
    let mode = [gl::MODULATE as i32];
    gles.TexEnviv(gl::TEXTURE_ENV, gl::TEXTURE_ENV_MODE, mode.as_ptr());
    gles.Color4f(1., 1., 1., 1.);
    gles.VertexPointer(2, gl::FLOAT, 0, vertices.as_ptr().cast());
    gles.TexCoordPointer(2, gl::FLOAT, 0, uv.as_ptr().cast());
    gles.DrawArrays(gl::TRIANGLES, 0, (vertices.len() / 2) as _);
    gles.BindTexture(gl::TEXTURE_2D, binding as _);
    gles.PixelStorei(gl::UNPACK_ALIGNMENT, unpack);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translated_select_only_changes_its_own_rectangle() {
        let mut image = Image::from_bytes(ATLAS_EN).unwrap();
        assert_eq!(image.dimensions(), EN_SIZE);
        let before = image.pixels().to_vec();
        write_select_label(&mut image);
        let [left, top, width, height] = Icon::Select.pixels(true).map(|n| n as usize);
        let stride = EN_SIZE.0 as usize;
        let mut painted = 0;
        for (i, (old, new)) in before.chunks_exact(4).zip(image.pixels().chunks_exact(4)).enumerate() {
            if (left..left + width).contains(&(i % stride)) && (top..top + height).contains(&(i / stride)) {
                if new[3] != 0 { painted += 1; }
            } else {
                assert_eq!(old, new);
            }
        }
        assert!(painted > 100);
    }
    #[test]
    fn embedded_atlas_and_sprite_coordinates_agree() {
        let image = Image::from_bytes(ATLAS).unwrap();
        assert_eq!(image.dimensions(), SIZE);
        for icon in [
            Icon::E,
            Icon::Q,
            Icon::Escape,
            Icon::Enter,
            Icon::Alt,
            Icon::A,
            Icon::X,
            Icon::Arrows,
            Icon::Dpad,
            Icon::Select,
            Icon::Delete,
            Icon::Start,
        ] {
            for english in [false, true] {
                let r = icon.pixels(english);
                assert!(r[0] + r[2] <= SIZE.0 as f32 && r[1] + r[3] <= SIZE.1 as f32);
                let (mut vertices, mut uv) = (Vec::new(), Vec::new());
                sprite(&mut vertices, &mut uv, icon, 10., 20., 14., english, SIZE);
                assert_eq!(vertices.len(), uv.len());
                assert_eq!(vertices.len(), 12);
                assert!(uv.iter().all(|n| *n >= 0. && *n <= 1.));
            }
        }
    }
}
