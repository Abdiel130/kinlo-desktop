// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Las imágenes pequeñas que manda el celular (íconos de apps, fotos de remitentes y portadas):
//! PNG o JPEG en base64 que se decodifican una vez, en el hilo de red, a pixeles RGBA listos para
//! la UI y para las notificaciones del sistema.

use std::io::Cursor;
use std::sync::Arc;

use data_encoding::BASE64;

/// El lado más grande que se acepta en imágenes inline (íconos 64 px, portadas 256 px).
const MAX_SIDE: u32 = 512;
/// Memoria que puede usar el decodificador por imagen inline.
const DECODE_BUDGET: usize = 1 << 20;
/// El lado más grande que se acepta en adjuntos pedidos bajo demanda (hasta 1024 px).
const MAX_MEDIA_SIDE: u32 = 1280;
/// Memoria que puede usar el decodificador para un adjunto grande en PNG.
const MEDIA_DECODE_BUDGET: usize = 8 << 20;

/// Pixeles RGBA de 8 bits, sin premultiplicar. Clonar es barato.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{})", self.width, self.height)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PictureError {
    #[error("base64 inválido")]
    Base64,
    #[error("PNG inválido: {0}")]
    Png(String),
    #[error("JPEG inválido: {0}")]
    Jpeg(String),
    #[error("formato de imagen no soportado: {0}")]
    UnsupportedFormat(String),
    #[error("imagen de {0}x{1}, demasiado grande")]
    TooLarge(u32, u32),
}

impl Picture {
    /// Una imagen PNG en base64, como viaja en el protocolo.
    pub fn from_base64_png(text: &str) -> Result<Self, PictureError> {
        let bytes = BASE64
            .decode(text.trim().as_bytes())
            .map_err(|_| PictureError::Base64)?;
        Self::from_png(&bytes)
    }

    pub fn from_png(bytes: &[u8]) -> Result<Self, PictureError> {
        Self::from_png_limited(bytes, MAX_SIDE, DECODE_BUDGET)
    }

    fn from_png_limited(
        bytes: &[u8],
        max_side: u32,
        decode_budget: usize,
    ) -> Result<Self, PictureError> {
        let png = |e: png::DecodingError| PictureError::Png(e.to_string());
        let mut decoder = png::Decoder::new_with_limits(
            Cursor::new(bytes),
            png::Limits {
                bytes: decode_budget,
            },
        );
        // Paletas, grises y 16 bits terminan como 8 bits por canal.
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(png)?;
        let (width, height) = {
            let info = reader.info();
            (info.width, info.height)
        };
        if width == 0 || height == 0 || width > max_side || height > max_side {
            return Err(PictureError::TooLarge(width, height));
        }
        let size = reader
            .output_buffer_size()
            .ok_or_else(|| PictureError::Png("tamaño desconocido".into()))?;
        let mut buffer = vec![0; size];
        let frame = reader.next_frame(&mut buffer).map_err(png)?;
        buffer.truncate(frame.buffer_size());
        let rgba = to_rgba(&buffer, frame.color_type)
            .ok_or_else(|| PictureError::Png(format!("color {:?}", frame.color_type)))?;
        Ok(Self {
            width,
            height,
            rgba: rgba.into(),
        })
    }

    /// Una portada: JPEG en base64.
    pub fn from_base64_jpeg(text: &str) -> Result<Self, PictureError> {
        let bytes = BASE64
            .decode(text.trim().as_bytes())
            .map_err(|_| PictureError::Base64)?;
        Self::from_jpeg_limited(&bytes, MAX_SIDE)
    }

    /// Un adjunto de notificación (`"jpeg"` o `"png"` en base64), hasta 1280 px por lado.
    pub fn from_media_base64(format: &str, text: &str) -> Result<Self, PictureError> {
        let bytes = BASE64
            .decode(text.trim().as_bytes())
            .map_err(|_| PictureError::Base64)?;
        match format {
            "jpeg" => Self::from_jpeg_limited(&bytes, MAX_MEDIA_SIDE),
            "png" => Self::from_png_limited(&bytes, MAX_MEDIA_SIDE, MEDIA_DECODE_BUDGET),
            other => Err(PictureError::UnsupportedFormat(other.to_owned())),
        }
    }

    fn from_jpeg_limited(bytes: &[u8], max_side: u32) -> Result<Self, PictureError> {
        use zune_jpeg::zune_core::colorspace::ColorSpace;
        use zune_jpeg::zune_core::options::DecoderOptions;

        let options = DecoderOptions::default()
            .jpeg_set_out_colorspace(ColorSpace::RGBA)
            .set_max_width(max_side as usize)
            .set_max_height(max_side as usize);
        let mut decoder = zune_jpeg::JpegDecoder::new_with_options(Cursor::new(bytes), options);
        let jpeg = |e: zune_jpeg::errors::DecodeErrors| PictureError::Jpeg(e.to_string());
        decoder.decode_headers().map_err(jpeg)?;
        let info = decoder
            .info()
            .ok_or_else(|| PictureError::Jpeg("sin cabecera".into()))?;
        let (width, height) = (u32::from(info.width), u32::from(info.height));
        if width == 0 || height == 0 || width > max_side || height > max_side {
            return Err(PictureError::TooLarge(width, height));
        }
        let rgba = decoder.decode().map_err(jpeg)?;
        if rgba.len() != (width * height * 4) as usize {
            return Err(PictureError::Jpeg(format!("{} bytes", rgba.len())));
        }
        Ok(Self {
            width,
            height,
            rgba: rgba.into(),
        })
    }

    /// La imagen como PNG, para quien solo la acepta en un archivo (los avisos de Windows).
    #[cfg(any(windows, test))]
    pub fn to_png(&self) -> Result<Vec<u8>, PictureError> {
        let png = |e: png::EncodingError| PictureError::Png(e.to_string());
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(png)?;
        writer.write_image_data(&self.rgba).map_err(png)?;
        writer.finish().map_err(png)?;
        Ok(out)
    }
}

fn to_rgba(buffer: &[u8], color: png::ColorType) -> Option<Vec<u8>> {
    Some(match color {
        png::ColorType::Rgba => buffer.to_vec(),
        png::ColorType::Rgb => buffer
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buffer
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buffer.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    })
}

/// `#RRGGBB` → (r, g, b).
pub fn parse_tint(text: &str) -> Option<(u8, u8, u8)> {
    let hex = text.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some((channel(0)?, channel(2)?, channel(4)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un PNG de 2x1 hecho con el codificador del propio crate.
    fn png_of(color: png::ColorType, pixels: &[u8], width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(color);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("cabecera");
            writer.write_image_data(pixels).expect("datos");
        }
        out
    }

    #[test]
    fn decodes_rgba_and_rgb_from_base64() {
        let rgba = png_of(png::ColorType::Rgba, &[1, 2, 3, 4, 5, 6, 7, 8], 2, 1);
        let picture = Picture::from_base64_png(&BASE64.encode(&rgba)).expect("rgba");
        assert_eq!((picture.width, picture.height), (2, 1));
        assert_eq!(&*picture.rgba, &[1, 2, 3, 4, 5, 6, 7, 8]);

        let rgb = png_of(png::ColorType::Rgb, &[9, 8, 7, 6, 5, 4], 2, 1);
        let picture = Picture::from_png(&rgb).expect("rgb");
        assert_eq!(&*picture.rgba, &[9, 8, 7, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn rejects_garbage_and_huge_images() {
        assert!(Picture::from_base64_png("no es base64!").is_err());
        assert!(Picture::from_png(b"\x89PNG nada").is_err());
        let huge = png_of(png::ColorType::Grayscale, &vec![0; 600], 600, 1);
        assert!(matches!(
            Picture::from_png(&huge),
            Err(PictureError::TooLarge(600, 1))
        ));
        assert!(Picture::from_base64_jpeg(&BASE64.encode(b"\xFF\xD8 nada")).is_err());
    }

    #[test]
    fn decodes_a_jpeg_cover() {
        // JPEG de 8x8 de un solo color (rojo), el más chico posible.
        let jpeg = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wCEAAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAf/AABEIAAgACAMBEQACEQEDEQH/xABgAAABBQEBAQEBAQAAAAAAAAAAAQIDBAUGBwgJCgsBAAMBAQEBAQEBAQEAAAAAAAABAgMEBQYHCAkKCxABAAAAAAAAAAAAAAAAAAAAABEBAAAAAAAAAAAAAAAAAAAAAP/aAAwDAQACEQMRAD8A/J5/Bj/tBf/Z";
        let picture = Picture::from_base64_jpeg(jpeg).expect("jpeg");
        assert_eq!((picture.width, picture.height), (8, 8));
        assert_eq!(picture.rgba.len(), 8 * 8 * 4);
        assert!(picture.rgba[0] > 200 && picture.rgba[1] < 60 && picture.rgba[3] == 255);
    }

    #[test]
    fn png_round_trip_keeps_the_pixels() {
        let picture = Picture {
            width: 2,
            height: 1,
            rgba: vec![1, 2, 3, 4, 250, 251, 252, 0].into(),
        };
        let back = Picture::from_png(&picture.to_png().expect("png")).expect("de vuelta");
        assert_eq!(back, picture);
    }

    #[test]
    fn parses_tints() {
        assert_eq!(parse_tint("#25D366"), Some((0x25, 0xD3, 0x66)));
        assert_eq!(parse_tint("25D366"), None);
        assert_eq!(parse_tint("#ñ5D366"), None);
    }

    #[test]
    fn decodes_larger_media_and_rejects_unknown_formats() {
        let large_png = png_of(png::ColorType::Grayscale, &vec![42; 600], 600, 1);
        let picture =
            Picture::from_media_base64("png", &BASE64.encode(&large_png)).expect("png grande");
        assert_eq!((picture.width, picture.height), (600, 1));
        assert!(matches!(
            Picture::from_media_base64("webp", &BASE64.encode(&large_png)),
            Err(PictureError::UnsupportedFormat(_))
        ));
    }
}
